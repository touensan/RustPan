//! Operations stay behind RBAC; support credentials are short-lived, read-only and revocable.
use crate::{App,AppError,Input,Result,auth::{self,Actor},data,db};
use axum::{Json,http::header,response::{IntoResponse,Response}};
use serde_json::{Value,json};
use sqlx::{MySql,Transaction};
use std::path::Path;

fn reason(i:&Input)->Result<String>{let s=i.s("reason").trim().to_string();if !(4..=500).contains(&s.chars().count())||s.chars().any(char::is_control){return Err(AppError::bad("请填写 4–500 字的操作原因"))}Ok(s)}
fn user_reason(i:&Input)->Result<String>{let s=i.s("reason").trim().to_string();if s.chars().count()>500||s.chars().any(char::is_control){return Err(AppError::bad("操作备注不能超过 500 字或包含控制字符"))}Ok(if s.is_empty(){"管理员操作".into()}else{s})}
fn page(i:&Input)->(i64,i64){(i.s("pageNum").parse::<i64>().unwrap_or(1).clamp(1,1000000),i.s("pageSize").parse::<i64>().unwrap_or(10).clamp(1,200))}
pub(crate) async fn audit_tx(tx:&mut Transaction<'_,MySql>,actor:i64,action:&str,target_type:&str,target:&str,why:&str,details:Value)->Result<()>{
 sqlx::query("INSERT INTO pan_operations_audit(actor_id,action,target_type,target_id,reason,details_json) VALUES(?,?,?,?,?,?)").bind(actor).bind(action).bind(target_type).bind(target).bind(why).bind(details.to_string()).execute(&mut **tx).await?;Ok(())
}
pub async fn audit(app:&App,actor:i64,action:&str,target_type:&str,target:&str,why:&str,details:Value)->Result<()>{let mut tx=app.pool.begin().await?;audit_tx(&mut tx,actor,action,target_type,target,why,details).await?;tx.commit().await?;Ok(())}
const USERS:&str="SELECT u.user_id,u.user_name,u.nick_name,CASE WHEN COALESCE(u.avatar,'')<>'' THEN u.avatar WHEN CONVERT(COALESCE(p.email,u.email,'') USING utf8mb4) COLLATE utf8mb4_bin REGEXP _utf8mb4'^[1-9][0-9]{4,11}@qq\\.com$' COLLATE utf8mb4_bin THEN CONCAT('https://q1.qlogo.cn/g?b=qq&nk=',SUBSTRING_INDEX(CONVERT(COALESCE(p.email,u.email,'') USING utf8mb4) COLLATE utf8mb4_bin,_utf8mb4'@' COLLATE utf8mb4_bin,1),'&s=100') ELSE '' END AS avatar,COALESCE(p.email,u.email,'') AS email,u.phonenumber,u.status,u.create_time,COALESCE(s.group_id,1) AS group_id,g.name AS group_name,COALESCE(s.used_bytes,0) AS used_bytes,COALESCE(s.reserved_bytes,0) AS reserved_bytes,COALESCE(w.balance_cents,0) AS balance_cents,EXISTS(SELECT 1 FROM pan_api_key k WHERE k.user_id=u.user_id AND k.revoked_at IS NULL AND k.expires_at>NOW() AND k.password_stamp=SHA2(u.password,256)) AS api_active FROM sys_user u LEFT JOIN pan_account_profile p ON p.user_id=u.user_id LEFT JOIN pan_user_storage s ON s.user_id=u.user_id LEFT JOIN pan_file_groups g ON g.group_id=COALESCE(s.group_id,1) LEFT JOIN pan_wallet w ON w.user_id=u.user_id WHERE u.delete_time IS NULL";
async fn users(app:&App,i:&Input)->Result<Value>{
 let (n,size)=page(i);let term=i.s("search").chars().take(100).collect::<String>();let suffix=" AND (u.user_name LIKE ? OR u.nick_name LIKE ? OR u.email LIKE ?)";let args=vec![json!(format!("%{term}%"));3];
 let total=db::one(&app.pool,&format!("SELECT COUNT(*) AS total FROM sys_user u WHERE u.delete_time IS NULL{suffix}"),&args).await?;
 let rows=db::rows(&app.pool,&format!("{USERS}{suffix} ORDER BY u.user_id DESC LIMIT {size} OFFSET {}",(n-1)*size),&args).await?;Ok(json!({"code":200,"rows":rows,"total":total["total"]}))
}
async fn user_storage(app:&App,a:&Actor,uid:i64)->Result<Value>{
 a.require("pan:manage:user:list")?;
 let exists:Option<i64>=sqlx::query_scalar("SELECT CAST(user_id AS SIGNED) FROM sys_user WHERE user_id=? AND delete_time IS NULL").bind(uid).fetch_optional(&app.pool).await?;if exists.is_none(){return Err(AppError::missing())}
 let effective=crate::pan_billing::effective(app,uid).await?;
 let membership=db::one(&app.pool,"SELECT m.user_id,m.group_id,m.plan_id,m.status,m.starts_at,m.expires_at,m.paid,m.upload_size,m.storage_bytes,m.addon_storage_bytes,p.name AS plan_name,CASE WHEN m.status='active' AND m.starts_at<=NOW() AND (m.expires_at IS NULL OR m.expires_at>NOW()) THEN 'active' WHEN m.status='active' THEN 'expired' ELSE m.status END AS effective_status FROM pan_membership m LEFT JOIN pan_billing_plan p ON p.plan_id=m.plan_id WHERE m.user_id=?",&[json!(uid)]).await?;
 let files=db::rows(&app.pool,"SELECT CASE WHEN o.storage_pool='free_local' THEN 'temporary' ELSE 'longTerm' END AS storage_class,COUNT(*) AS file_count,CAST(COALESCE(SUM(f.byte_size),0) AS SIGNED) AS byte_size FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.user_id=? AND f.deleted_at IS NULL GROUP BY storage_class",&[json!(uid)]).await?;
 let migrations=db::rows(&app.pool,"SELECT status,COUNT(*) AS total,CAST(COALESCE(SUM(f.byte_size),0) AS SIGNED) AS byte_size FROM pan_paid_file_migration pm LEFT JOIN pan_files f ON f.file_id=pm.file_id WHERE pm.user_id=? GROUP BY status",&[json!(uid)]).await?;
 Ok(data(json!({"userId":uid,"effective":effective,"membership":membership,"files":files,"migrations":migrations})))
}
async fn edit_user(app:&App,a:&Actor,i:&Input,uid:i64,keep_group:bool)->Result<Value>{
 a.require("pan:manage:user:edit")?;if (uid==1||uid==a.id())&&!a.admin(){return Err(AppError::forbidden())}
 let why=user_reason(i)?;let status=i.s("status");let selected=i.body["groupId"].as_i64().filter(|v|*v>0);if !keep_group&&selected.is_none(){return Err(AppError::bad("请选择有效用户组"))}if !["0","1"].contains(&status.as_str()){return Err(AppError::bad("账号状态无效"))}if uid==a.id()&&status!="0"{return Err(AppError::bad("不能停用当前登录的管理员账号"))}
 let profile=if keep_group{None}else{
  let user_name=i.s("userName").trim().to_lowercase();
  if !(3..=30).contains(&user_name.len())||!user_name.bytes().all(|b|b.is_ascii_alphanumeric()||[b'_',b'-',b'.'].contains(&b))||!user_name.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)||!user_name.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric){return Err(AppError::bad("用户名需为 3–30 位字母、数字、下划线、点或短横线，首尾为字母或数字"))}
  let nick=i.s("nickName").trim().to_string();if nick.is_empty()||nick.chars().count()>30||nick.contains('\0'){return Err(AppError::bad("昵称需为 1–30 个字符"))}
  let email=i.s("email").trim().to_lowercase();if !email.is_empty()&&(email.len()>191||email.contains(['\r','\n'])||!email.is_ascii()||email.parse::<lettre::Address>().is_err()){return Err(AppError::bad("邮箱格式无效"))}
  let phone=i.s("phonenumber").trim().to_string();if phone.len()>20||phone.chars().any(char::is_control){return Err(AppError::bad("手机号格式无效"))}
  let avatar=i.s("avatar").trim().to_string();if avatar.len()>500||avatar.contains(['\r','\n'])||(!avatar.is_empty()&&!avatar.starts_with("/uploads/")&&!avatar.starts_with("https://")&&!avatar.starts_with("http://")){return Err(AppError::bad("头像必须是已上传图片或 HTTP(S) 地址"))}
  Some((user_name,nick,email,phone,avatar))
 };
 let mut tx=app.pool.begin().await?;let old=db::query("SELECT user_id,user_name,nick_name,email,phonenumber,avatar,status FROM sys_user WHERE user_id=? AND delete_time IS NULL FOR UPDATE",&[json!(uid)]).fetch_optional(&mut *tx).await?.ok_or_else(AppError::missing)?;let old=db::row(old)?;
 // Delegated operators cannot suspend an administrative identity or strip its membership.
 if !a.admin(){let privileged:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_user_role ur JOIN sys_role r ON r.role_id=ur.role_id JOIN sys_role_menu rm ON rm.role_id=r.role_id JOIN sys_menu m ON m.menu_id=rm.menu_id WHERE ur.user_id=? AND r.status='0' AND r.delete_time IS NULL AND (r.role_key='admin' OR m.perms LIKE 'system:%' OR m.perms LIKE 'pan:manage:%' OR m.perms LIKE 'pan:billing:manage%')").bind(uid).fetch_one(&mut *tx).await?;if privileged>0{return Err(AppError::forbidden())}}
 sqlx::query("INSERT IGNORE INTO pan_user_storage(principal,user_id,group_id) VALUES(?,?,1)").bind(format!("u:{uid}")).bind(uid).execute(&mut *tx).await?;
 let old_group:i64=sqlx::query_scalar("SELECT group_id FROM pan_user_storage WHERE user_id=? FOR UPDATE").bind(uid).fetch_one(&mut *tx).await?;
 let gid=if keep_group{old_group}else{selected.unwrap()};
 if !keep_group{let group:Option<i64>=sqlx::query_scalar("SELECT group_id FROM pan_file_groups WHERE group_id=? AND enabled=1").bind(gid).fetch_optional(&mut *tx).await?;if group.is_none(){return Err(AppError::bad("用户组不存在或已停用"))}}
 sqlx::query("UPDATE pan_user_storage SET group_id=? WHERE user_id=?").bind(gid).bind(uid).execute(&mut *tx).await?;
 if let Some((user_name,nick,email,phone,avatar))=&profile{
  let duplicate:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_user WHERE LOWER(user_name)=? AND user_id<>? AND delete_time IS NULL").bind(user_name).bind(uid).fetch_one(&mut *tx).await?;if duplicate>0{return Err(AppError::bad("用户名已被使用"))}
  let alias:Option<i64>=sqlx::query_scalar("SELECT user_id FROM pan_legacy_login_alias WHERE LOWER(alias)=?").bind(user_name).fetch_optional(&mut *tx).await?;if alias.is_some_and(|id|id!=uid){return Err(AppError::bad("该用户名已被历史账号保留"))}
  if !email.is_empty(){let duplicate:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_account_profile WHERE LOWER(email)=? AND user_id<>?").bind(email).bind(uid).fetch_one(&mut *tx).await?;if duplicate>0{return Err(AppError::bad("邮箱已被其他账号使用"))}}
  sqlx::query("UPDATE sys_user SET user_name=?,nick_name=?,email=?,phonenumber=?,avatar=?,status=?,update_by=?,update_time=NOW() WHERE user_id=?").bind(user_name).bind(nick).bind(email).bind(phone).bind(avatar).bind(&status).bind(db::scalar(&a.user["userName"])).bind(uid).execute(&mut *tx).await?;
  sqlx::query("INSERT INTO pan_account_profile(user_id,email,email_verified) VALUES(?,?,?) ON DUPLICATE KEY UPDATE email=VALUES(email),email_verified=VALUES(email_verified)").bind(uid).bind(if email.is_empty(){None}else{Some(email.as_str())}).bind(if email.is_empty(){0}else{1}).execute(&mut *tx).await?;
 }else{sqlx::query("UPDATE sys_user SET status=?,update_by=?,update_time=NOW() WHERE user_id=?").bind(&status).bind(db::scalar(&a.user["userName"])).bind(uid).execute(&mut *tx).await?;}
 if status=="1"{sqlx::query("DELETE FROM sys_access_token WHERE user_id=?").bind(uid).execute(&mut *tx).await?;sqlx::query("UPDATE pan_api_key SET revoked_at=COALESCE(revoked_at,NOW()) WHERE user_id=?").bind(uid).execute(&mut *tx).await?;}
 audit_tx(&mut tx,a.id(),"user.update","user",&uid.to_string(),&why,json!({"oldStatus":old["status"],"status":status,"oldGroupId":old_group,"groupId":gid,"identityChanged":profile.as_ref().is_some_and(|p|old["userName"]!=p.0||old["nickName"]!=p.1||old["email"]!=p.2||old["phonenumber"]!=p.3||old["avatar"]!=p.4)})).await?;tx.commit().await?;Ok(crate::ok())
}
async fn reset_user_password(app:&App,a:&Actor,i:&Input,uid:i64)->Result<Value>{
 a.require("pan:manage:user:edit")?;if (uid==1||uid==a.id())&&!a.admin(){return Err(AppError::forbidden())}let why=user_reason(i)?;let hash=auth::hash_password(i.s("password")).await?;
 let mut tx=app.pool.begin().await?;let exists:Option<i64>=sqlx::query_scalar("SELECT CAST(user_id AS SIGNED) FROM sys_user WHERE user_id=? AND delete_time IS NULL FOR UPDATE").bind(uid).fetch_optional(&mut *tx).await?;if exists.is_none(){return Err(AppError::missing())}
 sqlx::query("UPDATE sys_user SET password=?,update_by=?,update_time=NOW() WHERE user_id=?").bind(hash).bind(db::scalar(&a.user["userName"])).bind(uid).execute(&mut *tx).await?;sqlx::query("DELETE FROM sys_access_token WHERE user_id=?").bind(uid).execute(&mut *tx).await?;sqlx::query("UPDATE pan_api_key SET revoked_at=COALESCE(revoked_at,NOW()) WHERE user_id=?").bind(uid).execute(&mut *tx).await?;
 audit_tx(&mut tx,a.id(),"user.password.reset","user",&uid.to_string(),&why,json!({"sessionsRevoked":true,"apiKeysRevoked":true})).await?;tx.commit().await?;Ok(crate::ok())
}
async fn adjust_user_balance(app:&App,a:&Actor,i:&Input,uid:i64)->Result<Value>{
 a.require("pan:manage:user:edit")?;a.require("pan:billing:adjust")?;if (uid==1||uid==a.id())&&!a.admin(){return Err(AppError::forbidden())}let why=user_reason(i)?;let delta=i.body["deltaCents"].as_i64().filter(|v|*v>=-1_000_000&&*v<=1_000_000&&*v!=0).ok_or_else(||AppError::bad("单次余额调整须在 -10000 至 10000 元之间且不能为零"))?;let request=i.s("requestKey");if request.len()!=32||!request.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()){return Err(AppError::bad("请求标识无效"))}
 let mut tx=app.pool.begin().await?;let exists:Option<i64>=sqlx::query_scalar("SELECT CAST(user_id AS SIGNED) FROM sys_user WHERE user_id=? AND delete_time IS NULL FOR UPDATE").bind(uid).fetch_optional(&mut *tx).await?;if exists.is_none(){return Err(AppError::missing())}
 let balance=crate::pan_billing::wallet_entry(&mut tx,uid,delta,&format!("ops-adjust:{}:{request}",a.id()),"admin_adjust",&request,Some(a.id()),&why).await?;audit_tx(&mut tx,a.id(),"user.balance.adjust","user",&uid.to_string(),&why,json!({"deltaCents":delta,"balanceCents":balance,"requestKey":request})).await?;tx.commit().await?;Ok(data(json!({"userId":uid,"balanceCents":balance})))
}
async fn batch_users(app:&App,a:&Actor,i:&Input)->Result<Value>{
 a.require("pan:manage:user:edit")?;user_reason(i)?;
 if !["0","1"].contains(&i.s("status").as_str()){return Err(AppError::bad("账号状态无效"))}
 let values=i.body["userIds"].as_array().filter(|v|!v.is_empty()&&v.len()<=200).ok_or_else(||AppError::bad("一次请选择1–200个用户"))?;
 let mut ids=values.iter().map(|v|v.as_i64().filter(|n|*n>0).ok_or_else(||AppError::bad("用户编号无效"))).collect::<Result<Vec<_>>>()?;ids.sort();ids.dedup();
 let mut succeeded=Vec::new();let mut failed=Vec::new();
 for uid in ids{match edit_user(app,a,i,uid,true).await{Ok(_)=>succeeded.push(uid),Err(e)=>failed.push(json!({"userId":uid,"message":e.1}))}}
 Ok(data(json!({"succeeded":succeeded,"failed":failed})))
}
async fn batch_file_properties(app:&App,a:&Actor,i:&Input)->Result<Value>{
 a.require("pan:manage:file:list")?;a.require("pan:manage:file:edit")?;let why=reason(i)?;
 let visibility=if i.body.get("visibility").is_some(){let value=i.s("visibility");if !["public","hidden","private","paused"].contains(&value.as_str()){return Err(AppError::bad("文件可见性无效"))}Some(value)}else{None};
 let cents=if let Some(value)=i.body.get("priceCents"){a.require("pan:paid:configure")?;let cents=value.as_i64().filter(|n|*n>=0).ok_or_else(||AppError::bad("价格须为非负整数分"))?;
  let (minimum,maximum):(i64,i64)=sqlx::query_as("SELECT min_price_cents,max_price_cents FROM pan_paid_config WHERE config_id=1").fetch_one(&app.pool).await?;
  if cents>0&&(cents<minimum||cents>maximum){return Err(AppError::bad("价格不在允许范围内"))}Some(cents)
 }else{None};
 let password_mode=i.body.get("passwordMode").map(|_|i.s("passwordMode")).unwrap_or_else(||"keep".into());
 let password=match password_mode.as_str(){
  "keep"=>None,"clear"=>Some(None),"set"=>{let value=i.s("password");if !(4..=32).contains(&value.chars().count())||value.chars().any(char::is_control){return Err(AppError::bad("提取码需4至32个字符"))}
   Some(Some(auth::hash_access_code(app,value,12).await?))
  },_=>return Err(AppError::bad("提取码修改模式无效"))
 };
 if visibility.is_none()&&cents.is_none()&&password.is_none(){return Err(AppError::bad("请选择要修改的可见性、价格或提取码"))}
 let values=i.body["fileIds"].as_array().filter(|v|!v.is_empty()&&v.len()<=200).ok_or_else(||AppError::bad("一次请选择1–200个文件"))?;
 let mut ids=values.iter().map(|v|v.as_str().filter(|s|s.len()==32&&s.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase())).map(str::to_owned).ok_or_else(||AppError::bad("文件编号无效"))).collect::<Result<Vec<_>>>()?;ids.sort();ids.dedup();
 let mut succeeded=Vec::new();let mut failed=Vec::new();
 for id in ids{match file_properties(app,a,&id,visibility.as_deref(),cents,password.as_ref(),&why).await{Ok(())=>succeeded.push(id),Err(e)=>failed.push(json!({"fileId":id,"message":e.1}))}}
 Ok(data(json!({"succeeded":succeeded,"failed":failed})))
}
async fn file_properties(app:&App,a:&Actor,id:&str,visibility:Option<&str>,cents:Option<i64>,password:Option<&Option<String>>,why:&str)->Result<()>{
 let mut tx=app.pool.begin().await?;
 let row:Option<(Option<i64>,String,String,String)>=sqlx::query_as("SELECT f.user_id,f.principal,f.visibility,o.storage_pool FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=? AND f.deleted_at IS NULL FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
 let (owner,principal,old_visibility,storage_pool)=row.ok_or_else(AppError::missing)?;
 if storage_pool=="free_local"&&visibility.is_some_and(|value|value!="public"){return Err(AppError::bad("公益免费存储的文件必须公开展示"))}
 if cents.is_some_and(|v|v>0)&&owner.is_none(){return Err(AppError::bad("匿名文件不能设置收费价格"))}
 sqlx::query("INSERT IGNORE INTO pan_file_access(file_id) VALUES(?)").bind(id).execute(&mut *tx).await?;
 let old_cents:i64=sqlx::query_scalar("SELECT price_cents FROM pan_file_access WHERE file_id=? FOR UPDATE").bind(id).fetch_one(&mut *tx).await?;
 if let Some(value)=visibility{
  sqlx::query("UPDATE pan_files SET visibility=?,updated_at=NOW() WHERE file_id=?").bind(value).bind(id).execute(&mut *tx).await?;
 }
 if visibility.is_some()||password.is_some(){
  sqlx::query("UPDATE pan_file_access SET access_version=access_version+1 WHERE file_id=?").bind(id).execute(&mut *tx).await?;
  sqlx::query("DELETE FROM pan_file_grant WHERE file_id=?").bind(id).execute(&mut *tx).await?;
 }
 if let Some(value)=password{sqlx::query("UPDATE pan_file_access SET password_hash=? WHERE file_id=?").bind(value).bind(id).execute(&mut *tx).await?;}
 if let Some(value)=cents{sqlx::query("UPDATE pan_file_access SET price_cents=? WHERE file_id=?").bind(value).bind(id).execute(&mut *tx).await?;}
 audit_tx(&mut tx,a.id(),"file.properties","file",id,why,json!({"oldVisibility":old_visibility,"visibility":visibility,"oldPriceCents":old_cents,"priceCents":cents,"passwordChanged":password.is_some()})).await?;
 sqlx::query("INSERT INTO pan_file_events(actor_user_id,principal,file_id,action,detail) VALUES(?,?,?,'file.manage','批量修改文件访问属性；详见运营审计')").bind(a.id()).bind(principal).bind(id).execute(&mut *tx).await?;
 tx.commit().await?;Ok(())
}
async fn revoke_api(app:&App,a:&Actor,i:&Input,uid:i64)->Result<Value>{a.require("pan:manage:user:revoke-api")?;if uid==1&&!a.admin(){return Err(AppError::forbidden())}let why=user_reason(i)?;let mut tx=app.pool.begin().await?;let count=sqlx::query("UPDATE pan_api_key SET revoked_at=COALESCE(revoked_at,NOW()) WHERE user_id=?").bind(uid).execute(&mut *tx).await?.rows_affected();audit_tx(&mut tx,a.id(),"api.revoke","user",&uid.to_string(),&why,json!({"affected":count})).await?;tx.commit().await?;Ok(crate::ok())}
async fn impersonate(app:&App,a:&Actor,i:&Input,uid:i64)->Result<Value>{
 a.require("pan:manage:user:impersonate")?;a.superuser()?;if uid==1||uid==a.id(){return Err(AppError::bad("不能模拟超级管理员或本人"))}let why=user_reason(i)?;
 app.gates.lock().unwrap().rate(format!("support-start:{}",a.id()),30)?;
 let target=auth::actor_for_user(app,uid).await?;let token=auth::random_hex(32);let hash=auth::token_hash(&token);let source=auth::token_hash(&auth::bearer(&i.headers));let mut tx=app.pool.begin().await?;
 let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_access_token WHERE token_hash=? AND user_id=? AND expires_at>NOW()").bind(&source).bind(a.id()).fetch_one(&mut *tx).await?;if active!=1{return Err(AppError::forbidden())}
 sqlx::query("INSERT INTO sys_access_token(user_id,token_hash,ip,browser,expires_at) VALUES(?,?,?,'RustPan read-only support',DATE_ADD(NOW(),INTERVAL 5 MINUTE))").bind(uid).bind(&hash).bind(&i.ip).execute(&mut *tx).await?;
 sqlx::query("INSERT INTO pan_support_session(token_hash,actor_id,actor_session_hash,target_user_id,reason,expires_at) VALUES(?,?,?,?,?,DATE_ADD(NOW(),INTERVAL 5 MINUTE))").bind(&hash).bind(a.id()).bind(source).bind(uid).bind(&why).execute(&mut *tx).await?;
 audit_tx(&mut tx,a.id(),"support.start","user",&uid.to_string(),&why,json!({"readOnly":true,"expiresIn":300})).await?;tx.commit().await?;
 Ok(data(json!({"token":token,"expiresIn":300,"userId":uid,"userName":target.user["userName"],"readOnly":true})))
}
async fn directory(name:&str,path:&Path)->Value{
 let metadata=tokio::fs::metadata(path).await;let exists=metadata.as_ref().is_ok_and(|m|m.is_dir());
 // Probe a random file only inside this instance's own configured runtime directory.
 let writable=if exists{let probe=path.join(format!(".rustpan-diagnostic-{}",auth::random_hex(8)));match tokio::fs::OpenOptions::new().write(true).create_new(true).open(&probe).await{Ok(file)=>{drop(file);tokio::fs::remove_file(probe).await.is_ok()},Err(_)=>false}}else{false};
 json!({"name":name,"exists":exists,"writable":writable})
}
async fn diagnostics(app:&App)->Result<Value>{
 let applied:i64=sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE success=1").fetch_one(&app.pool).await?;
 let root=crate::pan_files::data_root();let mut directories=Vec::new();for name in ["","staging","zip","objects"]{directories.push(directory(if name.is_empty(){"运行数据"}else{name},&root.join(name)).await)}
 let mut workers=Vec::new();for (name,table,enabled) in [("内容审核","pan_moderation_jobs",crate::env("RUSTPAN_MODERATION_WORKER","true")!="false"),("离线下载","pan_offline_task",crate::env("RUSTPAN_OFFLINE_WORKER","true")!="false"),("分享打包","pan_zip_jobs",true),("存储迁移","pan_storage_migration",true)]{
  let row=db::one(&app.pool,&format!("SELECT CAST(COALESCE(SUM(status IN('queued','pending')),0) AS SIGNED) AS queued,CAST(COALESCE(SUM(status='processing'),0) AS SIGNED) AS processing FROM {table}"),&[]).await?;workers.push(json!({"name":name,"enabled":enabled,"queued":db::num(&row["queued"]),"processing":db::num(&row["processing"])}));
 }
 let payment=crate::extra::settings(app,"payment",true).await?;let mail=crate::extra::settings(app,"mail",true).await?;let oauth=crate::pan_accounts::settings(app,"auth",true).await?;let ai=crate::pan_accounts::integration_config(app,"ai").await?;
 let s3:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_storage_pool WHERE driver='s3' AND enabled=1 AND read_only=0").fetch_one(&app.pool).await?;
 let modules=vec![json!({"name":"站点与认证","enabled":true,"detail":if oauth["enabled"]==true && (oauth["qqEnabled"]==true||oauth["wxEnabled"]==true){"本地账号与 OAuth 已配置"}else{"本地账号；OAuth 未启用"},"route":"/manage/accounts"}),json!({"name":"支付网关","enabled":payment["enabled"]==true,"detail":"易支付协议与交易履约分开核对","route":"/system/settings"}),json!({"name":"SMTP 邮件","enabled":mail["enabled"]==true,"detail":"验证码队列与发送日志","route":"/manage/accounts"}),json!({"name":"内容审核","enabled":ai["enabled"]==true,"detail":"本地规则、ClamAV 与模型队列；故障转人工","route":"/manage/moderation"}),json!({"name":"私有对象存储","enabled":s3>0,"detail":"公开旧存储只读，新写入使用私有池","route":"/manage/storage"}),json!({"name":"缓存监控","enabled":!crate::env("REDIS_URL","").is_empty(),"detail":"只管理本应用缓存前缀","route":"/monitor/cache"}),json!({"name":"任务调度","enabled":crate::env("SCHEDULER_ENABLED","true")!="false","detail":"UTC 白名单任务与执行日志","route":"/monitor/job"}),json!({"name":"代码生成","enabled":true,"detail":"Rust SQLx/Axum 与 Vue 元数据模板；生成后需编译审查","route":"/tool/gen"})];
 Ok(data(json!({"installed":true,"initializationLocked":true,"version":env!("CARGO_PKG_VERSION"),"uptimeSeconds":app.started.elapsed().as_secs(),"database":{"connected":true,"poolSize":app.pool.size(),"idleConnections":app.pool.num_idle(),"migrationsApplied":applied},"directories":directories,"workers":workers,"modules":modules})))
}
const AUDIT:&str="SELECT o.audit_id,o.actor_id,u.user_name AS actor_name,o.action,o.target_type,o.target_id,o.reason,o.created_at FROM pan_operations_audit o LEFT JOIN sys_user u ON u.user_id=o.actor_id";
async fn audit_list(app:&App,i:&Input)->Result<Value>{let (n,size)=page(i);let total:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_operations_audit").fetch_one(&app.pool).await?;Ok(json!({"code":200,"total":total,"rows":db::rows(&app.pool,&format!("{AUDIT} ORDER BY o.audit_id DESC LIMIT {size} OFFSET {}",(n-1)*size),&[]).await?}))}
fn csv_cell(s:&str)->String{let mut value=s.to_string();if value.starts_with(['=','+','-','@','\t','\r','\n']){value.insert(0,'\'')}format!("\"{}\"",value.replace('"',"\"\""))}
async fn export(app:&App,a:&Actor,i:&Input,kind:&str)->Result<Response>{
 a.require("pan:manage:export")?;let (permission,sql,fields)=match kind{
 "files"=>("pan:manage:file:list","SELECT file_id,user_id,name,byte_size,visibility,security_status,deleted_at,created_at FROM pan_files ORDER BY created_at DESC LIMIT 10001",vec!["fileId","userId","name","byteSize","visibility","securityStatus","deletedAt","createdAt"]),
 "users"=>("pan:manage:user:list","SELECT user_id,user_name,nick_name,email,status,create_time FROM sys_user WHERE delete_time IS NULL ORDER BY user_id DESC LIMIT 10001",vec!["userId","userName","nickName","email","status","createTime"]),
 "orders"=>("pan:billing:manage","SELECT order_id,user_id,kind,amount_cents,pay_type,status,created_at FROM pan_billing_order ORDER BY created_at DESC LIMIT 10001",vec!["orderId","userId","kind","amountCents","payType","status","createdAt"]),
 "shares"=>("pan:manage:share:list","SELECT share_id,user_id,code,title,status,created_at FROM pan_shares ORDER BY share_id DESC LIMIT 10001",vec!["shareId","userId","code","title","status","createdAt"]),
 "audit"=>("pan:manage:audit:list","SELECT audit_id,actor_id,action,target_type,target_id,reason,created_at FROM pan_operations_audit ORDER BY audit_id DESC LIMIT 10001",vec!["auditId","actorId","action","targetType","targetId","reason","createdAt"]),_=>return Err(AppError::missing())};a.require(permission)?;
 let number=i.s("pageNum").parse::<i64>().unwrap_or(1).clamp(1,100000);
 let sql=format!("{sql} OFFSET {}",(number-1)*10000);
 let mut rows=db::rows(&app.pool,&sql,&[]).await?;let more=rows.len()>10000;rows.truncate(10000);
 let mut csv=format!("\u{feff}{}\r\n",fields.join(","));for row in &rows{csv.push_str(&fields.iter().map(|field|csv_cell(&db::scalar(&row[*field]))).collect::<Vec<_>>().join(","));csv.push_str("\r\n")}
 audit(app,a.id(),"report.export",kind,kind,"管理报表导出",json!({"rows":rows.len(),"pageNum":number})).await?;
 let mut response=([(header::CONTENT_TYPE,"text/csv; charset=utf-8"),(header::CONTENT_DISPOSITION,"attachment; filename=rustpan-report.csv"),(header::CACHE_CONTROL,"no-store")],csv).into_response();
 response.headers_mut().insert("x-export-page",number.to_string().parse().unwrap());response.headers_mut().insert("x-export-has-more",if more{"true"}else{"false"}.parse().unwrap());Ok(response)
}
pub async fn handle(app:&App,a:&Actor,i:&Input)->Result<Option<Response>>{
 let Some(path)=i.path.strip_prefix("pan/manage/operations/")else{return Ok(None)};if a.api_credential||a.support_by.is_some(){return Err(AppError::forbidden())}
 let value=match(i.method.as_str(),path){
 ("GET","diagnostics")=>{a.require("pan:manage:operations:view")?;diagnostics(app).await?},
 ("GET","users")=>{a.require("pan:manage:user:list")?;users(app,i).await?},
 ("GET","groups")=>{a.require("pan:manage:user:list")?;data(json!(db::rows(&app.pool,"SELECT group_id,name,enabled FROM pan_file_groups ORDER BY group_id",&[]).await?))},
 ("GET","audit")=>{a.require("pan:manage:audit:list")?;audit_list(app,i).await?},
 ("POST","users/batch")=>batch_users(app,a,i).await?,
 ("POST","files/batch")=>batch_file_properties(app,a,i).await?,
 ("POST",p)if p.starts_with("export/")=>return Ok(Some(export(app,a,i,p.trim_start_matches("export/")).await?)),
 (_,p)if p.starts_with("users/")=>{let pieces=p.split('/').collect::<Vec<_>>();let uid=pieces.get(1).and_then(|s|s.parse::<i64>().ok()).filter(|v|*v>0).ok_or_else(AppError::missing)?;match(i.method.as_str(),pieces.len(),pieces.get(2).copied().unwrap_or("")){("PUT",2,"")=>edit_user(app,a,i,uid,false).await?,("GET",3,"storage")=>user_storage(app,a,uid).await?,("POST",3,"reset-password")=>reset_user_password(app,a,i,uid).await?,("POST",3,"adjust-balance")=>adjust_user_balance(app,a,i,uid).await?,("POST",3,"revoke-api")=>revoke_api(app,a,i,uid).await?,("POST",3,"impersonate")=>impersonate(app,a,i,uid).await?,_=>return Err(AppError::missing())}},
 _=>return Err(AppError::missing())};Ok(Some(Json(value).into_response()))
}
#[cfg(test)]mod tests{use super::*;#[test]fn export_neutralizes_formula_and_quotes(){assert_eq!(csv_cell("=1+1"),"\"'=1+1\"");assert_eq!(csv_cell("a\"b"),"\"a\"\"b\"");}}

/// Fixed maintenance targets. Each domain retains its own lease/transaction safety.
pub async fn maintenance(app:&App,target:&str)->Result<String>{
 match target{
  "pan.upload.cleanup"=>Ok(crate::pan_files::cleanup_once(app).await?.to_string()),
  "pan.zip.cleanup"=>{crate::pan_shares::cleanup_expired(app).await?;Ok("过期与失败打包清理已执行".into())},
  "pan.statistics.cleanup"=>{crate::pan_statistics::cleanup_once(app).await?;Ok("访问事件和过期汇总清理已执行".into())},
  "pan.subscription.expire"=>{let count=sqlx::query("UPDATE pan_membership SET status='expired' WHERE status='active' AND expires_at IS NOT NULL AND expires_at<=NOW() LIMIT 1000").execute(&app.pool).await?.rows_affected();Ok(format!("已登记 {count} 条到期订阅；权限按请求时效判定"))},
  "pan.moderation.recover"=>{
   let count=sqlx::query("UPDATE pan_moderation_jobs j JOIN pan_files f ON f.file_id=j.file_id SET j.status='queued',j.lease_token=NULL,j.lease_until=NULL,j.next_attempt_at=NOW() WHERE j.status='processing' AND (j.lease_until IS NULL OR j.lease_until<NOW()) AND f.deleted_at IS NULL").execute(&app.pool).await?.rows_affected();Ok(format!("已恢复 {count} 个过期审核租约，仍由单审核 worker 执行"))
  },
  "pan.session.cleanup"=>{
   let mut tx=app.pool.begin().await?;
   let count=sqlx::query("DELETE FROM sys_access_token WHERE expires_at<=NOW() LIMIT 1000").execute(&mut *tx).await?.rows_affected();
   sqlx::query("DELETE FROM pan_support_session WHERE expires_at<=NOW() LIMIT 1000").execute(&mut *tx).await?;
   sqlx::query("DELETE FROM pan_operations_audit WHERE created_at<DATE_SUB(NOW(),INTERVAL 365 DAY) LIMIT 5000").execute(&mut *tx).await?;tx.commit().await?;Ok(format!("已清理 {count} 个过期会话与支持会话/一年以上运营审计"))
  },
  _=>Err(AppError::bad("任务不在网盘维护白名单中"))
 }
}
pub async fn cli_status(app:&App)->Result<Value>{diagnostics(app).await}
