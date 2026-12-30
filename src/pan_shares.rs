//! Revocable logical shares and private, bounded ZIP jobs. No ZIP path is public/static.
#[path = "pan_zip.rs"]
mod zip_jobs;
use crate::{App,AppError,Result,auth,data,pan_accounts,pan_files::{self,FileAccess}};
use crate::pan_moderation::mask_public_text;
use axum::{Json,Router,extract::{DefaultBodyLimit,Path,Query,State},http::{HeaderMap,HeaderValue,Method,StatusCode,Uri,header},response::{IntoResponse,Response},routing::{get,post}};
use chrono::{NaiveDateTime,Utc};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use sqlx::FromRow;
use std::collections::{HashMap,HashSet};

pub use zip_jobs::{create_owned_zip,owned_pack_info,start};
/// Whitelisted scheduler task: expiration cleanup only, no cache eviction or generation.
pub async fn cleanup_expired(app:&App)->Result<()>{zip_jobs::cleanup_once(app,false).await}
pub fn router()->Router<App>{Router::new()
 .route("/pan/shares",get(list).post(create))
 .route("/pan/shares/{id}",get(detail).put(update).delete(remove))
 .route("/pan/public/shares/{code}",get(public_detail))
 .route("/pan/public/shares/{code}/unlock",post(unlock))
 .route("/pan/public/shares/{code}/files/{id}/download",get(download))
 .route("/pan/public/shares/{code}/zip",post(zip_jobs::create_shared))
 .merge(zip_jobs::router()).layer(DefaultBodyLimit::max(64*1024))}
pub fn public_router()->Router<App>{Router::new().route("/s/{code}",get(shell)).route("/pan/s/{code}",get(shell)).route("/pan/s/{code}/download/{id}",get(legacy_download).options(crate::pan_public::options)).route("/pan/s/{code}/pack",get(legacy_pack).options(crate::pan_public::options))}
async fn shell(State(app):State<App>,headers:HeaderMap,uri:Uri)->Result<Response>{crate::pan_public::share_shell(&app,&headers,&uri).await}
#[derive(Clone,FromRow,Serialize)]
#[serde(rename_all="camelCase")]
struct Share{share_id:i64,code:String,user_id:i64,title:String,description:String,#[serde(skip)]password_hash:Option<String>,expires_at:Option<NaiveDateTime>,status:String,access_version:i64,price_cents:i64,view_count:i64,download_count:i64,deleted_at:Option<NaiveDateTime>,created_at:NaiveDateTime,updated_at:NaiveDateTime}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct ShareInput{title:String,#[serde(default)]description:String,file_ids:Vec<String>,password:Option<String>,#[serde(default)]clear_password:bool,expires_at:Option<String>,#[serde(default="active")]status:String}
fn active()->String{"active".into()}
fn valid_id(id:&str)->Result<()>{if id.len()!=32||!id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(AppError::missing());}Ok(())}
async fn actor(app:&App,h:&HeaderMap)->Result<auth::Actor>{let a=crate::pan_api::file_actor(app,h).await?;pan_accounts::require_bound_email(app,&a).await?;Ok(a)}
async fn permission(app:&App,h:&HeaderMap,s:&Share,own:&str,manage:&str)->Result<auth::Actor>{let a=actor(app,h).await?;if a.id()==s.user_id{a.require(own)?;}else{if a.api_credential{return Err(AppError::forbidden());}a.require(manage)?;}Ok(a)}
async fn share(app:&App,id:i64)->Result<Share>{sqlx::query_as("SELECT * FROM pan_shares WHERE share_id=? AND deleted_at IS NULL").bind(id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)}
async fn by_code(app:&App,code:&str)->Result<Share>{if code.is_empty()||code.len()>64||!code.bytes().all(|b|b.is_ascii_alphanumeric()){return Err(AppError::missing());}sqlx::query_as("SELECT * FROM pan_shares WHERE code=? AND deleted_at IS NULL").bind(code).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)}
fn live(s:&Share)->Result<()>{if s.deleted_at.is_some()||s.status!="active"{return Err(AppError::missing());}if s.expires_at.is_some_and(|v|v<=Utc::now().naive_utc()){return Err(AppError(StatusCode::GONE,"分享已过期".into()));}Ok(())}
async fn file(app:&App,id:&str)->Result<FileAccess>{valid_id(id)?;sqlx::query_as("SELECT f.*,o.sha256,o.md5,o.storage_pool,o.object_path FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=?").bind(id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)}
async fn items(app:&App,id:i64)->Result<Vec<String>>{Ok(sqlx::query_scalar("SELECT file_id FROM pan_share_items WHERE share_id=? ORDER BY position").bind(id).fetch_all(&app.pool).await?)}
fn shareable(f:&FileAccess,owner:i64)->Result<()>{if f.user_id!=Some(owner){return Err(AppError::forbidden());}if f.deleted_at.is_some()||!matches!(f.visibility.as_str(),"public"|"hidden"){return Err(AppError::bad("分享文件须属于同一所有者且外链为公开或隐藏；请先修改文件外链设置"));}pan_files::ensure_content_allowed(f)}
fn summary(s:&Share,count:i64,bytes:i64)->Value{json!({"shareId":s.share_id,"code":s.code,"userId":s.user_id,"title":s.title,"description":s.description,"status":s.status,"expiresAt":s.expires_at,"passwordRequired":s.password_hash.is_some(),"fileCount":count,"totalBytes":bytes,"priceCents":s.price_cents,"viewCount":s.view_count,"downloadCount":s.download_count,"createdAt":s.created_at,"updatedAt":s.updated_at,"url":format!("/s/{}",s.code)})}
async fn totals(app:&App,id:i64)->Result<(i64,i64)>{Ok(sqlx::query_as("SELECT COUNT(*),CAST(COALESCE(SUM(COALESCE(f.byte_size,0)),0) AS SIGNED) FROM pan_share_items i LEFT JOIN pan_files f ON f.file_id=i.file_id WHERE i.share_id=?").bind(id).fetch_one(&app.pool).await?)}
async fn list(State(app):State<App>,headers:HeaderMap,Query(q):Query<HashMap<String,String>>)->Result<Json<Value>>{
 let a=actor(&app,&headers).await?;let all=q.get("scope").is_some_and(|s|s=="all");if all{if a.api_credential{return Err(AppError::forbidden());}a.require("pan:manage:share:list")?;}else{a.require("pan:share:list")?;}
 let page=q.get("pageNum").and_then(|s|s.parse::<i64>().ok()).unwrap_or(1).clamp(1,100000);let size=q.get("pageSize").and_then(|s|s.parse::<i64>().ok()).unwrap_or(10).clamp(1,200);
 let keyword=q.get("keyword").map(|s|s.chars().take(100).collect::<String>()).unwrap_or_default();let status=q.get("status").cloned().unwrap_or_default();let like=format!("%{keyword}%");
 let filter=" FROM pan_shares WHERE deleted_at IS NULL AND (?=1 OR user_id=?) AND title LIKE ? AND (?='' OR status=?)";
 let total:i64=sqlx::query_scalar(&format!("SELECT COUNT(*){filter}")).bind(all).bind(a.id()).bind(&like).bind(&status).bind(&status).fetch_one(&app.pool).await?;
 let shares=sqlx::query_as::<_,Share>(&format!("SELECT *{filter} ORDER BY share_id DESC LIMIT ? OFFSET ?")).bind(all).bind(a.id()).bind(like).bind(&status).bind(&status).bind(size).bind((page-1)*size).fetch_all(&app.pool).await?;
 let mut rows=Vec::new();for s in shares{let(n,b)=totals(&app,s.share_id).await?;rows.push(summary(&s,n,b));}Ok(Json(data(json!({"rows":rows,"total":total,"pageNum":page,"pageSize":size}))))
}
async fn detail(State(app):State<App>,Path(id):Path<i64>,headers:HeaderMap)->Result<Json<Value>>{let s=share(&app,id).await?;permission(&app,&headers,&s,"pan:share:list","pan:manage:share:list").await?;let ids=items(&app,id).await?;let mut files=Vec::new();for id in &ids{match file(&app,id).await{Ok(f)=>files.push(json!({"fileId":id,"name":f.name,"size":f.byte_size,"extension":f.extension,"visibility":f.visibility,"securityStatus":f.security_status,"deleted":f.deleted_at.is_some()})),Err(e)if e.0==StatusCode::NOT_FOUND=>files.push(json!({"fileId":id,"name":"文件已移除","missing":true})),Err(e)=>return Err(e)}}let(n,b)=totals(&app,s.share_id).await?;let mut v=summary(&s,n,b);v["fileIds"]=json!(ids);v["files"]=json!(files);Ok(Json(data(v)))}
async fn validated(app:&App,input:&ShareInput,owner:i64)->Result<(Option<NaiveDateTime>,Vec<String>)>{
 if input.title.trim().is_empty()||input.title.chars().count()>120||input.description.chars().count()>500||!matches!(input.status.as_str(),"active"|"paused"){return Err(AppError::bad("分享名称、说明或状态无效"));}
 let expiry=input.expires_at.as_deref().filter(|s|!s.is_empty()).map(|s|chrono::DateTime::parse_from_rfc3339(s).map(|t|t.naive_utc()).or_else(|_|NaiveDateTime::parse_from_str(s,"%Y-%m-%dT%H:%M:%S")).map_err(|_|AppError::bad("有效期格式无效"))).transpose()?;
 if expiry.is_some_and(|e|e<=Utc::now().naive_utc()){return Err(AppError::bad("有效期须晚于现在"));}let ids=unique_ids(&input.file_ids,100)?;for id in &ids{shareable(&file(app,id).await?,owner)?;}Ok((expiry,ids))
}
fn unique_ids(ids:&[String],max:usize)->Result<Vec<String>>{if ids.is_empty()||ids.len()>max{return Err(AppError::bad(&format!("请选择 1 至 {max} 个文件")));}let mut set=HashSet::new();let mut out=Vec::new();for id in ids{valid_id(id)?;if set.insert(id.clone()){out.push(id.clone());}}Ok(out)}
async fn password(app:&App,s:&str)->Result<String>{if !(4..=64).contains(&s.chars().count())||s.chars().any(char::is_control){return Err(AppError::bad("提取码须为 4 至 64 个字符"));}auth::hash_access_code(app,s.to_owned(),10).await}
async fn create(State(app):State<App>,headers:HeaderMap,Json(input):Json<ShareInput>)->Result<Json<Value>>{let a=actor(&app,&headers).await?;a.require("pan:share:create")?;let(expiry,ids)=validated(&app,&input,a.id()).await?;let hash=match input.password.as_deref().filter(|s|!s.is_empty()){Some(s)=>Some(password(&app,s).await?),None=>None};
 let mut tx=app.pool.begin().await?;sqlx::query("SELECT user_id FROM sys_user WHERE user_id=? FOR UPDATE").bind(a.id()).fetch_one(&mut *tx).await?;let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_shares WHERE user_id=? AND deleted_at IS NULL").bind(a.id()).fetch_one(&mut *tx).await?;if count>=1000{return Err(AppError::bad("最多保留 1000 个分享，请先删除不用的分享"));}
 let code=auth::random_hex(16);let id=sqlx::query("INSERT INTO pan_shares(code,user_id,title,description,password_hash,expires_at,status) VALUES(?,?,?,?,?,?,?)").bind(&code).bind(a.id()).bind(input.title.trim()).bind(input.description.trim()).bind(hash).bind(expiry).bind(input.status).execute(&mut *tx).await?.last_insert_id() as i64;
 for(pos,file_id)in ids.iter().enumerate(){sqlx::query("INSERT INTO pan_share_items(share_id,file_id,position) VALUES(?,?,?)").bind(id).bind(file_id).bind(pos as i32).execute(&mut *tx).await?;}tx.commit().await?;let s=share(&app,id).await?;let(n,b)=totals(&app,id).await?;Ok(Json(data(summary(&s,n,b)))) }
async fn update(State(app):State<App>,Path(id):Path<i64>,headers:HeaderMap,Json(input):Json<ShareInput>)->Result<Json<Value>>{let s=share(&app,id).await?;permission(&app,&headers,&s,"pan:share:edit","pan:manage:share:edit").await?;
 if input.status=="paused" && input.title==s.title && input.description==s.description && input.password.as_deref().is_none_or(str::is_empty) && !input.clear_password && input.file_ids==items(&app,id).await? {
  sqlx::query("UPDATE pan_shares SET status='paused',access_version=access_version+1 WHERE share_id=? AND deleted_at IS NULL").bind(id).execute(&app.pool).await?;let paused=share(&app,id).await?;let(n,b)=totals(&app,id).await?;return Ok(Json(data(summary(&paused,n,b))));
 }
 let(expiry,ids)=validated(&app,&input,s.user_id).await?;
 let hash=if input.clear_password{None}else if let Some(p)=input.password.as_deref().filter(|s|!s.is_empty()){Some(password(&app,p).await?)}else{s.password_hash};
 let mut tx=app.pool.begin().await?;let changed=sqlx::query("UPDATE pan_shares SET title=?,description=?,password_hash=?,expires_at=?,status=?,access_version=access_version+1 WHERE share_id=? AND access_version=? AND deleted_at IS NULL").bind(input.title.trim()).bind(input.description.trim()).bind(hash).bind(expiry).bind(input.status).bind(id).bind(s.access_version).execute(&mut *tx).await?.rows_affected();if changed!=1{return Err(AppError(StatusCode::CONFLICT,"分享已更新，请刷新后重试".into()));}
 sqlx::query("DELETE FROM pan_share_items WHERE share_id=?").bind(id).execute(&mut *tx).await?;for(pos,file_id)in ids.iter().enumerate(){sqlx::query("INSERT INTO pan_share_items(share_id,file_id,position) VALUES(?,?,?)").bind(id).bind(file_id).bind(pos as i32).execute(&mut *tx).await?;}tx.commit().await?;let s=share(&app,id).await?;let(n,b)=totals(&app,id).await?;Ok(Json(data(summary(&s,n,b))))}
async fn remove(State(app):State<App>,Path(id):Path<i64>,headers:HeaderMap)->Result<Json<Value>>{let s=share(&app,id).await?;permission(&app,&headers,&s,"pan:share:delete","pan:manage:share:delete").await?;sqlx::query("UPDATE pan_shares SET deleted_at=NOW(),access_version=access_version+1 WHERE share_id=? AND deleted_at IS NULL").bind(id).execute(&app.pool).await?;Ok(Json(data(json!({"deleted":true}))))}
fn cookie(h:&HeaderMap,key:&str)->Option<String>{h.get(header::COOKIE)?.to_str().ok()?.split(';').filter_map(|v|v.trim().split_once('=')).find(|(k,_)|*k==key).map(|(_,v)|v.to_owned())}
fn set_cookie(app:&App,response:&mut Response,key:&str,token:&str,seconds:i64)->Result<()>{let secure=if app.url.starts_with("https://"){"; Secure"}else{""};response.headers_mut().append(header::SET_COOKIE,HeaderValue::from_str(&format!("{key}={token}; HttpOnly; Path=/; SameSite=Lax; Max-Age={seconds}{secure}")).map_err(|_|AppError::bad("授权Cookie失败"))?);response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));Ok(())}
async fn unlocked(app:&App,s:&Share,h:&HeaderMap)->Result<bool>{live(s)?;if s.password_hash.is_none(){return Ok(true);}let Some(token)=cookie(h,&format!("pan_share_{}",s.code))else{return Ok(false)};let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_share_grants WHERE token_hash=? AND share_id=? AND access_version=? AND expires_at>NOW()").bind(auth::token_hash(&token)).bind(s.share_id).bind(s.access_version).fetch_one(&app.pool).await?;Ok(n==1)}
async fn require_share(app:&App,s:&Share,h:&HeaderMap,a:Option<&auth::Actor>)->Result<crate::pan_paid::SharePurchaseContext>{
 // Share state and extraction code always precede paid authorization. The returned
 // context is server-created and covers only the purchase's immutable file manifest.
 if !unlocked(app,s,h).await?{return Err(AppError(StatusCode::UNAUTHORIZED,"请输入分享提取码".into()));}
 crate::pan_paid::ensure_share_download(app,s.share_id,s.access_version,s.price_cents,s.user_id,h,a).await
}
async fn shared_file(app:&App,s:&Share,id:&str,h:&HeaderMap,a:Option<auth::Actor>)->Result<FileAccess>{let paid=require_share(app,s,h,a.as_ref()).await?;let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_share_items WHERE share_id=? AND file_id=?").bind(s.share_id).bind(id).fetch_one(&app.pool).await?;if n!=1{return Err(AppError::missing());}let f=file(app,id).await?;shareable(&f,s.user_id)?;crate::pan_public::authorize_content_for_share(app,id,h,&HashMap::new(),false,a,&paid).await}
async fn public_detail(State(app):State<App>,Path(code):Path<String>,headers:HeaderMap)->Result<Json<Value>>{let s=by_code(&app,&code).await?;let open=unlocked(&app,&s,&headers).await?;let(n,b)=totals(&app,s.share_id).await?;let mut v=summary(&s,n,b);
 v["title"] = json!(mask_public_text(&s.title));
 v["description"] = json!(mask_public_text(&s.description));
 v.as_object_mut().unwrap().remove("userId");v.as_object_mut().unwrap().remove("shareId");let mut files=Vec::new();if open{for id in items(&app,s.share_id).await?{let f=file(&app,&id).await?;shareable(&f,s.user_id)?;let policy:Option<(Option<String>,i64)>=sqlx::query_as("SELECT password_hash,price_cents FROM pan_file_access WHERE file_id=?").bind(&id).fetch_optional(&app.pool).await?;let(has_password,price)=policy.map(|(p,c)|(p.is_some(),c)).unwrap_or((false,0));files.push(json!({"fileId":id,"name":mask_public_text(&f.name),"size":f.byte_size,"extension":mask_public_text(&f.extension),"passwordRequired":has_password,"priceCents":price,"downloadUrl":format!("/api/pan/public/shares/{code}/files/{id}/download")}));}}if open{sqlx::query("UPDATE pan_shares SET view_count=view_count+1,updated_at=updated_at WHERE share_id=?").bind(s.share_id).execute(&app.pool).await?;}Ok(Json(data(json!({"share":v,"unlocked":open,"files":files}))))}
#[derive(Deserialize)]struct Unlock{code:String}
async fn unlock(State(app):State<App>,Path(code):Path<String>,headers:HeaderMap,Json(input):Json<Unlock>)->Result<Response>{let s=by_code(&app,&code).await?;live(&s)?;app.gates.lock().unwrap().rate(format!("pan:share:unlock:{code}"),20)?;if input.code.chars().count()>256||input.code.chars().any(char::is_control){return Err(AppError(StatusCode::UNAUTHORIZED,"提取码错误".into()));}if let Some(hash)=&s.password_hash{if !auth::verify_access_code(&app,input.code,hash.clone()).await?{return Err(AppError(StatusCode::UNAUTHORIZED,"提取码错误".into()));}}let token=auth::random_hex(32);sqlx::query("INSERT INTO pan_share_grants(token_hash,share_id,access_version,expires_at) VALUES(?,?,?,DATE_ADD(NOW(),INTERVAL 1 HOUR))").bind(auth::token_hash(&token)).bind(s.share_id).bind(s.access_version).execute(&app.pool).await?;let mut r=Json(data(json!({"unlocked":true}))).into_response();set_cookie(&app,&mut r,&format!("pan_share_{code}"),&token,3600)?;let _=headers;Ok(r)}
async fn download(State(app):State<App>,Path((code,id)):Path<(String,String)>,headers:HeaderMap,method:Method)->Result<Response>{let s=by_code(&app,&code).await?;let a=if crate::pan_api::raw_bearer(&headers).is_empty(){None}else{Some(actor(&app,&headers).await?)};let f=shared_file(&app,&s,&id,&headers,a).await?;let response=crate::pan_storage::serve_content(&app,&f,&headers,method==Method::HEAD,false).await?;if method!=Method::HEAD&&response.status().is_success(){sqlx::query("UPDATE pan_shares SET download_count=download_count+1,updated_at=updated_at WHERE share_id=?").bind(s.share_id).execute(&app.pool).await?;}Ok(response)}

async fn legacy_download(State(app):State<App>,Path((code,id)):Path<(String,String)>,headers:HeaderMap,method:Method)->Result<Response>{
 let s=by_code(&app,&code).await?;valid_id(&id)?;let mapped:Option<String>=sqlx::query_scalar("SELECT f.file_id FROM pan_share_items i JOIN pan_files f ON f.file_id=i.file_id JOIN pan_objects o ON o.object_id=f.object_id WHERE i.share_id=? AND (f.file_id=? OR o.md5=?) ORDER BY i.position LIMIT 1").bind(s.share_id).bind(&id).bind(&id).fetch_optional(&app.pool).await?;
 download(State(app),Path((code,mapped.ok_or_else(AppError::missing)?)),headers,method).await
}
async fn legacy_pack(State(app):State<App>,Path(code):Path<String>,headers:HeaderMap,method:Method)->Result<Response>{if method==Method::HEAD{return Err(AppError::bad("打包需要创建持久任务，请使用POST接口"));}zip_jobs::create_shared(State(app),Path(code),headers,Json(zip_jobs::ZipInput{file_ids:Vec::new()})).await}
/// Legacy action fields are translated into the same Rust share commands, never a second domain.
pub(crate) async fn legacy_action(app:&App,h:&HeaderMap,action:&str,fields:&HashMap<String,String>)->Result<Value>{
 let a=actor(app,h).await?;let get=|key:&str|fields.get(key).cloned().unwrap_or_default();
 let id=get("id").parse::<i64>().ok().or_else(||get("share_id").parse().ok()).unwrap_or(0);
 if action=="share_delete"{let Json(v)=remove(State(app.clone()),Path(id),h.clone()).await?;return Ok(json!({"code":0,"msg":"分享已删除","data":v["data"]}));}
 let previous=if action=="share_save"{let s=share(app,id).await?;if s.user_id!=a.id(){return Err(AppError::forbidden());}Some(s)}else{None};
 let raw=fields.get("hashes").or_else(||fields.get("hash"));let mut ids=Vec::new();
 if let Some(raw)=raw{let chunks=raw.split([',','|','\n']).map(str::trim).filter(|v|!v.is_empty()).collect::<Vec<_>>();if chunks.len()>100{return Err(AppError::bad("独立分享最多100项"));}
  for identifier in chunks{valid_id(identifier)?;let found:Option<String>=sqlx::query_scalar("SELECT f.file_id FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.user_id=? AND (f.file_id=? OR o.md5=?) AND f.deleted_at IS NULL ORDER BY f.created_at DESC,f.file_id LIMIT 1").bind(a.id()).bind(identifier).bind(identifier).fetch_optional(&app.pool).await?;ids.push(found.ok_or_else(AppError::missing)?);}}
 else if let Some(s)=&previous{ids=items(app,s.share_id).await?;}
 if fields.get("price").or_else(||fields.get("download_price")).is_some_and(|v|v.parse::<f64>().map(|n|n!=0.0).unwrap_or(true)){return Err(AppError::bad("付费分享请使用付费业务设置"));}
 let expires=fields.get("expires_at").map(|s|{if let Ok(v)=NaiveDateTime::parse_from_str(s,"%Y-%m-%d %H:%M"){v.format("%Y-%m-%dT%H:%M:%S").to_string()}else{s.clone()}}).or_else(||previous.as_ref().and_then(|s|s.expires_at.map(|v|v.format("%Y-%m-%dT%H:%M:%S").to_string())));
 let pass=fields.get("password").or_else(||fields.get("pwd")).cloned();let input=ShareInput{title:fields.get("title").or_else(||fields.get("name")).cloned().filter(|v|!v.is_empty()).or_else(||previous.as_ref().map(|s|s.title.clone())).unwrap_or_else(||"文件分享".into()),description:fields.get("description").cloned().or_else(||previous.as_ref().map(|s|s.description.clone())).unwrap_or_default(),file_ids:ids,clear_password:pass.as_deref()==Some(""),password:pass,expires_at:expires,status:fields.get("status").cloned().filter(|v|!v.is_empty()).or_else(||previous.as_ref().map(|s|s.status.clone())).unwrap_or_else(active)};
 let Json(v)=if previous.is_some(){update(State(app.clone()),Path(id),h.clone(),Json(input)).await?}else{create(State(app.clone()),h.clone(),Json(input)).await?};let d=&v["data"];Ok(json!({"code":0,"msg":"分享已保存","id":d["shareId"],"share":d,"url":d["url"],"share_url":d["url"]}))
}
