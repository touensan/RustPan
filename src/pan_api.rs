//! Credentials are scoped capabilities for explicit file/API routes, never admin sessions.
use crate::{App,AppError,Result,Input,auth,data,db,pan_accounts,pan_files};
use axum::{Json,Router,body::Body,extract::{ConnectInfo,DefaultBodyLimit,FromRequest,Multipart,Request,State},http::{HeaderMap,HeaderValue,Method,StatusCode,header},response::{IntoResponse,Response,Redirect},routing::any};
use serde_json::{Value,json};
use std::{collections::{HashSet,HashMap},net::SocketAddr,sync::{Arc,OnceLock},time::Duration};

static UPLOADS:OnceLock<Arc<tokio::sync::Semaphore>>=OnceLock::new();
pub fn router()->Router<App>{
    Router::new().route("/pan/api",any(entry)).route("/pan/api.php",any(entry)).route("/api.php",any(entry)).layer(DefaultBodyLimit::disable())
}
pub fn api_router()->Router<App>{Router::new().route("/pan/openapi",any(entry)).layer(DefaultBodyLimit::disable())}
async fn entry(State(app):State<App>,ConnectInfo(peer):ConnectInfo<SocketAddr>,request:Request)->Result<Response>{
    let ip=crate::request_context::client_ip(peer,request.headers()).to_string();
    app.gates.lock().unwrap().rate(format!("pan:openapi:ip:{ip}"),1200)?;
    if request.method()==Method::POST&&request.headers().get(header::CONTENT_TYPE).and_then(|v|v.to_str().ok()).is_some_and(|v|v.starts_with("multipart/form-data")){return multipart_upload(&app,request).await;}
    let (parts,body)=request.into_parts();let params:HashMap<String,String>=serde_urlencoded::from_str(parts.uri.query().unwrap_or("")).map_err(|_|AppError::bad("查询参数无效"))?;
    if parts.method==Method::GET&&params.get("action").is_none_or(|s|s.is_empty()){return Ok(Redirect::temporary("/admin/pan/api").into_response());}
    let bytes=tokio::time::timeout(Duration::from_secs(30),axum::body::to_bytes(body,64*1024)).await.map_err(|_|network_timeout())?.map_err(|_|AppError::bad("API表单最多64KiB"))?;
    let value=if bytes.is_empty(){json!({})}else if parts.headers.get(header::CONTENT_TYPE).and_then(|v|v.to_str().ok()).is_some_and(|v|v.starts_with("application/json")){serde_json::from_slice(&bytes).map_err(|_|AppError::bad("JSON无效"))?}else{json!(serde_urlencoded::from_bytes::<HashMap<String,String>>(&bytes).map_err(|_|AppError::bad("表单无效"))?)};
    let input=Input{method:parts.method,path:"pan/openapi".into(),headers:parts.headers,params,body:value,ip};
    let mut response=legacy_action(&app,&input).await?;response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));Ok(response)
}
struct UploadGuard{app:App,user:i64,id:Option<String>}
impl Drop for UploadGuard{fn drop(&mut self){if let Some(id)=self.id.take(){let app=self.app.clone();let user=self.user;tokio::spawn(async move{let _=pan_files::cancel_task_upload(&app,user,&id).await;});}}}
async fn multipart_upload(app:&App,request:Request)->Result<Response>{
    let headers=request.headers().clone();let mut fields:HashMap<String,String>=serde_urlencoded::from_str(request.uri().query().unwrap_or("")).map_err(|_|AppError::bad("查询参数无效"))?;
    let pool=UPLOADS.get_or_init(||Arc::new(tokio::sync::Semaphore::new(2))).clone();let _permit=pool.try_acquire_owned().map_err(|_|AppError(StatusCode::TOO_MANY_REQUESTS,"API上传繁忙".into()))?;
    let mut multipart=Multipart::from_request(request,app).await.map_err(|_|AppError::bad("上传表单无效"))?;
    let mut guard=UploadGuard{app:app.clone(),user:0,id:None};
    let value=tokio::time::timeout(Duration::from_secs(1200),async{
        let mut count=0;let mut actor=None;let mut actual=0_i64;
        while let Some(mut field)=tokio::time::timeout(Duration::from_secs(60),multipart.next_field()).await.map_err(|_|network_timeout())?.map_err(|_|AppError::bad("上传表单中断"))?{
            count+=1;if count>24{return Err(AppError::bad("上传字段过多"));}
            let key=field.name().unwrap_or("").to_owned();
            if matches!(key.as_str(),"file"|"myfile")&&field.file_name().is_some(){
                if guard.id.is_some(){return Err(AppError::bad("每次上传一个文件"));}
                let caller=if let Some(key)=fields.get("api_key").filter(|s|!s.is_empty()){authenticate(app,key).await?}else{legacy_actor(app,&headers).await?};
                caller.require("pan:file:upload")?;pan_accounts::require_bound_email(app,&caller).await?;
                let effective=crate::pan_billing::effective(app,caller.id()).await?;if effective.enabled!=1||effective.allow_api!=1{return Err(AppError::forbidden());}
                let pool_key=crate::pan_storage::select_pool(app,Some(caller.id())).await?;
                let pool_driver=crate::pan_storage::pool_driver(app,&pool_key).await?;
                let global=crate::env("RUSTPAN_MAX_FILE_BYTES","1073741824").parse::<i64>().unwrap_or(1024*1024*1024).clamp(1,8*1024*1024*1024);
                let mut max=if pool_driver=="s3"{
                    if effective.max_file_bytes>0{effective.max_file_bytes.min(crate::pan_storage::S3_OBJECT_LIMIT)}else{crate::pan_storage::S3_OBJECT_LIMIT}
                }else if effective.max_file_bytes>0{global.min(effective.max_file_bytes)}else{global};
                if effective.max_storage_bytes>0&&(!effective.paid||effective.overage_cents_per_gib<=0){
                    let used:Option<(i64,i64)>=sqlx::query_as("SELECT used_bytes,reserved_bytes FROM pan_user_storage WHERE user_id=?").bind(caller.id()).fetch_optional(&app.pool).await?;
                    let(used,reserved)=used.unwrap_or((0,0));max=max.min(effective.max_storage_bytes.saturating_sub(used).saturating_sub(reserved));
                }
                let declared=fields.get("size").map(|v|v.parse::<i64>().map_err(|_|AppError::bad("大小无效"))).transpose()?;
                let total=headers.get(header::CONTENT_LENGTH).and_then(|v|v.to_str().ok()).and_then(|v|v.parse::<i64>().ok());
                let ceiling=declared.unwrap_or_else(||total.unwrap_or(max).min(max));if ceiling<1||ceiling>max{return Err(AppError::bad("文件超过允许大小或可用空间"));}
                let name=fields.get("name").filter(|v|!v.is_empty()).cloned().unwrap_or_else(||field.file_name().unwrap().to_owned());
                let budget=fields.get("maxOverageCents").map(|v|v.parse::<i64>().map_err(|_|AppError::bad("超额费用上限须为整数分"))).transpose()?.unwrap_or(0);
                if !(0..=1_000_000).contains(&budget){return Err(AppError::bad("超额费用上限须为0至1000000分"));}
                let session=pan_files::begin_owned_budget(app,&caller,&name,ceiling,budget).await?;guard.user=caller.id();guard.id=Some(session.upload_id.clone());
                let mut buffer=Vec::with_capacity(session.chunk_bytes as usize);let mut index=0;
                while let Some(bytes)=tokio::time::timeout(Duration::from_secs(60),field.chunk()).await.map_err(|_|network_timeout())?.map_err(|_|AppError::bad("文件流中断"))?{
                    actual=actual.checked_add(bytes.len()as i64).ok_or_else(||AppError::bad("文件过大"))?;if actual>ceiling{return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"实际字节超过上传上限".into()));}
                    let mut offset=0;while offset<bytes.len(){let n=(session.chunk_bytes as usize-buffer.len()).min(bytes.len()-offset);buffer.extend_from_slice(&bytes[offset..offset+n]);offset+=n;
                        if buffer.len()==session.chunk_bytes as usize{pan_files::part_owned(app,&caller,&session.upload_id,index,Body::from(std::mem::take(&mut buffer))).await?;index+=1;buffer=Vec::with_capacity(session.chunk_bytes as usize);}
                    }
                }
                if actual<1||declared.is_some_and(|v|v!=actual){return Err(AppError::bad("实际文件大小与申报不符"));}
                pan_files::shrink_owned(app,&caller,&session.upload_id,actual).await?;
                if !buffer.is_empty(){pan_files::part_owned(app,&caller,&session.upload_id,index,Body::from(buffer)).await?;}
                actor=Some(caller);
            }else{
                if field.file_name().is_some(){return Err(AppError::bad("文件字段必须为file或myfile"));}
                let mut bytes=Vec::new();while let Some(chunk)=tokio::time::timeout(Duration::from_secs(60),field.chunk()).await.map_err(|_|network_timeout())?.map_err(|_|AppError::bad("表单字段中断"))?{if bytes.len()+chunk.len()>8192{return Err(AppError::bad("表单字段过长"));}bytes.extend_from_slice(&chunk);}
                if guard.id.is_some()&&matches!(key.as_str(),"api_key"|"name"|"maxOverageCents"){return Err(AppError::bad("api_key、name和费用上限应在file字段之前，也可使用Bearer头"));}
                fields.insert(key,String::from_utf8(bytes).map_err(|_|AppError::bad("表单编码无效"))?);
            }
        }
        let caller=actor.ok_or_else(||AppError::bad("请选择文件；凭据应位于文件字段之前"))?;
        if fields.get("size").is_some_and(|v|v.parse::<i64>().ok()!=Some(actual)){return Err(AppError::bad("表单大小与文件不符"));}
        if fields.get("callback").is_some_and(|v|!valid_callback(v)){return Err(AppError::bad("callback格式无效"));}
        if let Some(key)=fields.get("api_key").filter(|s|!s.is_empty()){authenticate(app,key).await?;}else{legacy_actor(app,&headers).await?;}
        let mut expected=Vec::new();for (name,len)in[("sha256",64),("hash",32)]{let value=fields.get(name).filter(|v|!v.is_empty()).map(|v|v.to_ascii_lowercase());if value.as_ref().is_some_and(|v|v.len()!=len||!v.bytes().all(|b|b.is_ascii_hexdigit())){return Err(AppError::bad("文件摘要格式无效"));}expected.push(value);}
        sqlx::query("UPDATE pan_upload_sessions SET expected_sha256=?,expected_md5=? WHERE upload_id=? AND user_id=? AND status='open'").bind(&expected[0]).bind(&expected[1]).bind(guard.id.as_deref().unwrap()).bind(caller.id()).execute(&app.pool).await?;
        pan_files::finish_owned(app,&caller,guard.id.as_deref().unwrap()).await
    }).await.map_err(|_|network_timeout())??;
    guard.id=None;legacy_response(json!({"code":0,"msg":"上传成功，文件进入审核","data":value}),fields.get("callback").map(String::as_str).unwrap_or(""))
}
fn network_timeout()->AppError{AppError(StatusCode::REQUEST_TIMEOUT,"上传读取超时，请使用分片接口重试".into())}
fn valid_callback(name:&str)->bool{!name.is_empty()&&name.len()<=64&&name.split('.').all(|part|{let mut bytes=part.bytes();bytes.next().is_some_and(|c|c.is_ascii_alphabetic()||c==b'_'||c==b'$')&&bytes.all(|c|c.is_ascii_alphanumeric()||c==b'_'||c==b'$')})}
fn legacy_response(value:Value,callback:&str)->Result<Response>{
    if callback.is_empty(){let mut response=Json(value).into_response();response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));return Ok(response);}
    if !valid_callback(callback){return Err(AppError::bad("callback格式无效"));}
    let json=value.to_string().replace('<',"\\u003c").replace('\u{2028}',"\\u2028").replace('\u{2029}',"\\u2029");
    Ok(([(header::CONTENT_TYPE,"application/javascript; charset=utf-8"),(header::CACHE_CONTROL,"no-store")],format!("{callback}({json});")).into_response())
}

fn scopes(value:&str)->HashSet<String>{value.split(',').filter(|s|!s.is_empty()).map(str::to_owned).collect()}
fn scoped_permissions(scopes:&HashSet<String>)->HashSet<String>{
    let mut out=HashSet::new();
    for scope in scopes {for permission in match scope.as_str(){
        "read"=>&["pan:file:list","pan:file:download"][..],
        "upload"=>&["pan:file:upload"][..],
        "delete"=>&["pan:file:delete"][..],
        "pack"=>&["pan:zip:create","pan:zip:list","pan:zip:download"][..],
        _=>&[][..],
    }{out.insert((*permission).to_owned());}}
    out
}
pub async fn file_actor(app:&App,headers:&HeaderMap)->Result<auth::Actor>{
    let token=raw_bearer(headers);
    if token.starts_with("rp_"){authenticate(app,&token).await}else{auth::actor(app,headers).await}
}
pub(crate) fn raw_bearer(headers:&HeaderMap)->String{
    headers.get(header::AUTHORIZATION).and_then(|v|v.to_str().ok()).and_then(|v|v.strip_prefix("Bearer ")).filter(|v|v.len()<=128).unwrap_or("").to_owned()
}
async fn legacy_actor(app:&App,headers:&HeaderMap)->Result<auth::Actor>{
    match file_actor(app,headers).await{Err(error)if error.0==StatusCode::UNAUTHORIZED=>authenticate(app,&raw_bearer(headers)).await,result=>result}
}
async fn authenticate(app:&App,token:&str)->Result<auth::Actor>{
    if token.len()<24||token.len()>128||!token.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'_'||c==b'-'){return Err(AppError::forbidden());}
    let hash=auth::token_hash(token);
    app.gates.lock().unwrap().rate(format!("pan:api:{hash}"),1200)?;
    actor_from_key_hash(app,&hash).await
}
pub(crate) async fn actor_from_key_hash(app:&App,hash:&str)->Result<auth::Actor>{
    if hash.len()!=64||!hash.bytes().all(|c|c.is_ascii_hexdigit()){return Err(AppError::forbidden());}
    let row=db::one(&app.pool,"SELECT user_id,scopes,password_stamp,legacy_key FROM pan_api_key WHERE key_hash=? AND revoked_at IS NULL AND expires_at>NOW()",&[json!(hash)]).await?;
    if row.is_null(){return Err(AppError(StatusCode::UNAUTHORIZED,"API Key已失效，请重新签发".into()));}
    let mut actor=auth::actor_for_user(app,db::num(&row["userId"])).await?;
    if auth::token_hash(&db::scalar(&actor.user["password"]))!=db::scalar(&row["passwordStamp"]){return Err(AppError(StatusCode::UNAUTHORIZED,"账户认证已变更，请重新签发API Key".into()));}
    pan_accounts::require_bound_email(app,&actor).await?;
    let effective=crate::pan_billing::effective(app,actor.id()).await?;
    if effective.enabled!=1||effective.allow_api!=1{return Err(AppError::forbidden());}
    let allowed=scoped_permissions(&scopes(&db::scalar(&row["scopes"])));
    if actor.admin(){actor.permissions=allowed;}else{actor.permissions.retain(|p|allowed.contains(p));}
    actor.api_credential=true;actor.roles.clear();actor.role_keys.clear();actor.menus.clear();
    sqlx::query("UPDATE pan_api_key SET last_used_at=NOW() WHERE key_hash=? AND (last_used_at IS NULL OR last_used_at<DATE_SUB(NOW(),INTERVAL 1 MINUTE))").bind(hash).execute(&app.pool).await?;
    Ok(actor)
}
async fn rotate(app:&App,actor:&auth::Actor,i:&Input)->Result<Value>{
    actor.require("pan:api:manage")?;
    let effective=crate::pan_billing::effective(app,actor.id()).await?;
    if effective.enabled!=1||effective.allow_api!=1{return Err(AppError::forbidden());}
    let requested=i.body["scopes"].as_array().map(|v|v.iter().filter_map(Value::as_str).map(str::to_owned).collect::<HashSet<_>>())
        .unwrap_or_else(||scopes("read,upload,delete,pack"));
    if requested.is_empty()||requested.iter().any(|s|!["read","upload","delete","pack"].contains(&s.as_str())){return Err(AppError::bad("请选择有效API权限"));}
    let days=i.body["days"].as_i64().unwrap_or(90);if !(1..=365).contains(&days){return Err(AppError::bad("Key有效期为1至365天"));}
    let key=format!("rp_{}",auth::random_hex(32));let mut sorted=requested.into_iter().collect::<Vec<_>>();sorted.sort();let granted=sorted.join(",");
    let mut tx=app.pool.begin().await?;
    let password:Option<String>=sqlx::query_scalar("SELECT password FROM sys_user WHERE user_id=? AND status='0' AND delete_time IS NULL FOR UPDATE").bind(actor.id()).fetch_optional(&mut *tx).await?;
    let password=password.ok_or_else(AppError::forbidden)?;
    sqlx::query("INSERT INTO pan_api_key(user_id,key_hash,key_prefix,scopes,password_stamp,expires_at) VALUES(?,?,?,?,?,DATE_ADD(NOW(),INTERVAL ? DAY)) ON DUPLICATE KEY UPDATE key_hash=VALUES(key_hash),key_prefix=VALUES(key_prefix),scopes=VALUES(scopes),password_stamp=VALUES(password_stamp),legacy_key=0,expires_at=VALUES(expires_at),revoked_at=NULL,last_used_at=NULL,created_at=NOW()")
        .bind(actor.id()).bind(auth::token_hash(&key)).bind(&key[..11]).bind(&granted).bind(auth::token_hash(&password)).bind(days).execute(&mut *tx).await?;
    tx.commit().await?;Ok(json!({"apiKey":key,"scopes":sorted,"expiresInDays":days,"shownOnce":true}))
}
pub async fn handle(app:&App,actor:&auth::Actor,i:&Input)->Result<Option<Response>>{
    if !i.path.starts_with("pan/api-key"){return Ok(None);}
    actor.require("pan:api:manage")?;
    let value=match(i.method.as_str(),i.path.as_str()){
        ("GET","pan/api-key")=>data(db::one(&app.pool,"SELECT key_prefix,scopes,legacy_key,expires_at,revoked_at,last_used_at,created_at FROM pan_api_key WHERE user_id=?",&[json!(actor.id())]).await?),
        ("POST","pan/api-key")=>data(rotate(app,actor,i).await?),
        ("DELETE","pan/api-key")=>{sqlx::query("UPDATE pan_api_key SET revoked_at=NOW() WHERE user_id=? AND revoked_at IS NULL").bind(actor.id()).execute(&app.pool).await?;data(json!({"revoked":true}))},
        _=>return Err(AppError::missing()),
    };Ok(Some(Json(value).into_response()))
}

async fn owned_id(app:&App,actor:&auth::Actor,id:&str)->Result<String>{
    if !(32..=64).contains(&id.len())||!id.bytes().all(|b|b.is_ascii_hexdigit()){return Err(AppError::missing());}
    let row:Option<String>=sqlx::query_scalar("SELECT f.file_id FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id LEFT JOIN pan_file_alias a ON a.file_id=f.file_id AND a.alias=? WHERE f.user_id=? AND (f.file_id=? OR a.alias=? OR o.md5=? OR o.sha256=?) ORDER BY f.created_at DESC,f.file_id DESC LIMIT 1")
        .bind(id).bind(actor.id()).bind(id).bind(id).bind(id).bind(id).fetch_optional(&app.pool).await?;
    row.ok_or_else(AppError::missing)
}
fn payload(row:&pan_files::FileAccess)->Value{
    json!({"fileId":row.file_id,"hash":row.file_id,"name":row.name,"size":row.byte_size,"extension":row.extension,"visibility":row.visibility,"securityStatus":row.security_status,"createdAt":row.created_at,"url":format!("/f/{}",row.file_id),"downurl":format!("/d/{}",row.file_id),"viewurl":format!("/v/{}",row.file_id)})
}
pub async fn legacy_action(app:&App,i:&Input)->Result<Response>{
    // This adapter alone accepts historical query/form keys; proxy logs omit query strings.
    let key=i.s("api_key");
    let actor=if !key.is_empty(){authenticate(app,&key).await?}else{legacy_actor(app,&i.headers).await?};
    pan_accounts::require_bound_email(app,&actor).await?;
    let permission=crate::pan_billing::effective(app,actor.id()).await?;
    if permission.enabled!=1||permission.allow_api!=1{return Err(AppError::forbidden());}
    if !i.s("callback").is_empty()&&!valid_callback(&i.s("callback")){return Err(AppError::bad("callback格式无效"));}
    let action=i.s("action");
    let value=match action.as_str(){
        "me"=>{actor.require("pan:file:list")?;json!({"uid":actor.id(),"username":actor.user["userName"],"groupId":permission.group_id,"groupName":permission.name})},
        "list"|"files"=>{
            actor.require("pan:file:list")?;
            let page=i.s("page").parse::<i64>().unwrap_or(1).clamp(1,100000);let size=i.s("page_size").parse::<i64>().unwrap_or(10).clamp(1,200);let kw=i.s("keyword");
            let rows=db::rows(&app.pool,"SELECT file_id AS hash,file_id,name,byte_size AS size,extension,visibility,security_status,created_at FROM pan_files WHERE user_id=? AND deleted_at IS NULL AND (?='' OR name LIKE CONCAT('%',?,'%')) ORDER BY created_at DESC,file_id DESC LIMIT ? OFFSET ?",&[json!(actor.id()),json!(kw),json!(kw),json!(size),json!((page-1)*size)]).await?;
            let total=db::one(&app.pool,"SELECT COUNT(*) total FROM pan_files WHERE user_id=? AND deleted_at IS NULL AND (?='' OR name LIKE CONCAT('%',?,'%'))",&[json!(actor.id()),json!(kw),json!(kw)]).await?;
            json!({"rows":rows,"total":total["total"],"page":page})
        },
        "info"|"file_info"|"get_file_info"|"links"|"file_links"=>{
            let raw=if i.s("hashes").is_empty(){i.s("hash")}else{i.s("hashes")};let values=raw.split([',','|']).filter(|v|!v.is_empty()).collect::<Vec<_>>();
            if values.is_empty()||values.len()>100{return Err(AppError::bad("每次查询1至100个文件"));}
            let mut rows=Vec::new();for id in values {let id=owned_id(app,&actor,id).await?;let row=pan_files::access_file(app,&actor,&id,pan_files::FilePurpose::Metadata).await?;rows.push(payload(&row));}
            if rows.len()==1{rows.remove(0)}else{json!(rows)}
        },
        "delete"|"file_delete"=>{
            if i.method!=Method::POST{return Err(AppError::bad("删除操作请使用POST"));}
            actor.require("pan:file:delete")?;
            let raw=if i.s("hashes").is_empty(){i.s("hash")}else{i.s("hashes")};let values=raw.split([',','|']).filter(|v|!v.is_empty()).collect::<Vec<_>>();
            if values.is_empty()||values.len()>100{return Err(AppError::bad("每次操作1至100个文件"));}
            let mut results=Vec::new();for raw in values{let result=async{let id=owned_id(app,&actor,raw).await?;pan_files::mutate_file(app,&actor,&id,"trash").await}.await;results.push(match result{Ok(())=>json!({"hash":raw,"success":true}),Err(e)=>json!({"hash":raw,"success":false,"message":e.1})});}json!({"results":results})
        },
        "reset_api_key"=>{if actor.api_credential{return Err(AppError::bad("请登录后台重置API Key"));}if i.method!=Method::POST{return Err(AppError::bad("重置Key请使用POST"));}rotate(app,&actor,i).await?},
        "pack_info"|"pack_download"=>{
            if action=="pack_info" {
                let raw=if i.s("hashes").is_empty(){i.s("hash")}else{i.s("hashes")};
                let values=raw.split([',','|']).filter(|v|!v.is_empty()).collect::<Vec<_>>();
                if values.is_empty()||values.len()>50{return Err(AppError::bad("每次预检1至50个文件"));}
                let mut ids=Vec::new();for raw in values{ids.push(owned_id(app,&actor,raw).await?);}
                return legacy_response(json!({"code":0,"msg":"预检成功","data":crate::pan_shares::owned_pack_info(app,&actor,ids).await?}),&i.s("callback"));
            }
            if i.method!=Method::POST{return Err(AppError::bad("创建打包任务请使用POST"));}
            let raw=i.s("hashes");let values=raw.split([',','|']).filter(|v|!v.is_empty()).collect::<Vec<_>>();if values.is_empty()||values.len()>50{return Err(AppError::bad("每次打包1至50个文件"));}
            let mut ids=Vec::new();for raw in values{ids.push(owned_id(app,&actor,raw).await?);}
            let mut headers=i.headers.clone();
            if actor.api_credential&&!key.is_empty(){headers.insert(header::AUTHORIZATION,HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_|AppError::forbidden())?);}
            return crate::pan_shares::create_owned_zip(app,&actor,ids,&headers).await;
        },
        _=>return Err(AppError::bad("未知API动作，请查看后台开放接口文档")),
    };
    let mut envelope=json!({"code":0,"msg":"ok","data":value});
    if action=="list"||action=="files"{envelope["rows"]=envelope["data"]["rows"].clone();envelope["total"]=envelope["data"]["total"].clone();}
    legacy_response(envelope,&i.s("callback"))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn scoped_keys_do_not_gain_admin_or_unrequested_operations(){let p=scoped_permissions(&scopes("read,pack"));assert!(p.contains("pan:file:list"));assert!(!p.contains("pan:file:delete"));assert!(!p.contains("pan:manage:file:download"));assert!(!p.contains("system:user:list"));}
    #[test]fn jsonp_requires_a_bounded_identifier_path(){for name in["app.callback","cb_1","$callback"]{assert!(valid_callback(name));}for name in["","alert(1)","a[0]","a..b","a-b","1cb","a;evil"]{assert!(!valid_callback(name));}}
}
