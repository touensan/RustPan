//! Historical pages and read APIs route to the same Rust domains with explicit protocol changes.
use crate::{App,AppError,Input,Result,auth};
use axum::{Json,Router,extract::{ConnectInfo,Request,State},http::{Method,StatusCode,header},response::{IntoResponse,Redirect,Response},routing::any};
use serde_json::json;
use std::{collections::HashMap,net::SocketAddr};
const CRONS:&[&str]=&["cron_enhanced.php","cron_glm_queue.php","cron_integrated.php","cron_mail_queue.php","cron_main.php","cron_migrate.php","cron_simple.php","cron_storage_check.php","cron_ultimate.php","cron_unified.php","cron_unified_optimized.php"];
fn page(path:&str)->Option<&'static str>{
 Some(match path{
 "login"|"login.php"=>"/admin/login",
 "user/profile"|"user/profile.php"|"user/settings"|"user/settings.php"=>"/admin/pan/account",
 "m.php"|"user/files"=>"/admin/pan/files",
 "user/shares"=>"/admin/pan/shares","user/trash"=>"/admin/pan/trash",
 "user/stats"=>"/admin/pan/statistics","user/admin"=>"/admin/manage",
 "user/earnings"=>"/admin/pan/paid",
 "user/subscription"|"user/subscribe"|"orders"|"orders.php"|"purchase"|"purchase.php"|"payment"|"payment.php"|"payment/success"|"payment_success.php"=>"/admin/pan/billing",
 "offline"|"offline.php"=>"/admin/pan/offline",
 "api/docs"|"api_docs.php"=>"/admin/pan/api",_=>return None})
}
pub fn router()->Router<App>{
 let mut r=Router::new();
 for prefix in ["","/pan"]{
  for name in ["login","login.php","user/profile","user/profile.php","user/settings","user/settings.php","m.php","user/files","user/shares","user/trash","user/stats","user/admin","user/earnings","user/subscription","user/subscribe","orders","orders.php","purchase","purchase.php","payment","payment.php","payment/success","payment_success.php","offline","offline.php","api/docs","api_docs.php","payment/notify","payment_notify.php","payment/return","payment_return.php","api_pack_info.php","batch_detection.php","check_file_status.php","check_file_status_simple.php","check_file_hash.php","clean_zip.php"] {r=r.route(&format!("{prefix}/{name}"),any(legacy));}
  for name in CRONS{r=r.route(&format!("{prefix}/{name}"),any(legacy));}
 }
 r=r.route("/pan/user/vue-api/{kind}",any(legacy)).route("/pan/user-vue3",any(legacy)).route("/pan/user-vue3/{*path}",any(legacy));
 for name in ["/pan/security-scan/{id}","/admin/file-preview/{id}","/admin/file-preview-token/{id}","/pan/user/download/{id}","/pan/s/{code}/pay"]{r=r.route(name,any(legacy));}
 for name in ["/pan/upload","/upload.php","/pan/upload.php"]{r=r.route(name,axum::routing::options(upload_options));}
 for name in ["/ajax.php","/pan/ajax","/pan/ajax.php"]{r=r.route(name,axum::routing::get(legacy));}
 r
}
fn redirect(path:&str,query:&HashMap<String,String>)->Response{
 let mut values=Vec::new();for(old,new)in[("page","pageNum"),("page_size","pageSize"),("limit","pageSize"),("kw","keyword"),("keyword","keyword"),("status","status"),("orderId","orderId"),("expires","expires"),("signature","signature")]{if let Some(v)=query.get(old).filter(|s|s.len()<=200){values.push((new,v));}}
 let encoded=serde_urlencoded::to_string(values).unwrap_or_default();let target=if encoded.is_empty(){path.to_owned()}else{format!("{path}?{encoded}")};Redirect::temporary(&target).into_response()
}
async fn input(peer:SocketAddr,request:Request)->Result<Input>{
 let(parts,body)=request.into_parts();let params:HashMap<String,String>=serde_urlencoded::from_str(parts.uri.query().unwrap_or("")).map_err(|_|AppError::bad("查询参数无效"))?;
 let bytes=axum::body::to_bytes(body,64*1024).await.map_err(|_|AppError::bad("兼容表单最多64KiB"))?;
 let body=if bytes.is_empty(){json!({})}else if parts.headers.get(header::CONTENT_TYPE).and_then(|v|v.to_str().ok()).is_some_and(|v|v.starts_with("application/json")){serde_json::from_slice(&bytes).map_err(|_|AppError::bad("JSON格式无效"))?}else{let fields:HashMap<String,String>=serde_urlencoded::from_bytes(&bytes).map_err(|_|AppError::bad("表单格式无效"))?;json!(fields)};
 if !body.is_object(){return Err(AppError::bad("兼容表单必须是对象"))}
 let ip=crate::request_context::client_ip(peer,&parts.headers).to_string();Ok(Input{method:parts.method,path:parts.uri.path().into(),params,body,headers:parts.headers,ip})
}
async fn legacy(State(app):State<App>,ConnectInfo(peer):ConnectInfo<SocketAddr>,request:Request)->Result<Response>{
 let original=request.uri().path().to_string();let name=original.strip_prefix("/pan/").unwrap_or_else(||original.trim_start_matches('/')).to_string();
 let mut i=input(peer,request).await?;app.gates.lock().unwrap().rate(format!("compat-router:{}",i.ip),1200)?;
 let mut response=if CRONS.contains(&name.as_str())||name.starts_with("security-scan/"){
  (StatusCode::GONE,Json(json!({"code":410,"msg":"此旧执行入口已停用，请使用统一后台的审核队列或白名单定时任务","replacement":"/admin/monitor/job"}))).into_response()
 }else if ["payment/notify","payment_notify.php","payment/return","payment_return.php"].contains(&name.as_str()){
  i.path=if name.contains("notify"){"system-config/payment/notify"}else{i.method=Method::GET;"system-config/payment/return"}.into();crate::payment::public(&app,&i).await?.ok_or_else(AppError::missing)?
 }else if let Some(target)=page(&name){
  if matches!(name.as_str(),"login"|"login.php")&&i.method==Method::POST{i.path="login".into();crate::pan_accounts::public_api(&app,&i).await?.ok_or_else(AppError::missing)?}
  else if i.method==Method::GET||i.method==Method::HEAD{redirect(target,&i.params)}
  else{Redirect::to(target).into_response()}
 }else if let Some(kind)=name.strip_prefix("user/vue-api/"){
  if i.method!=Method::GET&&i.method!=Method::HEAD{return Err(AppError(StatusCode::METHOD_NOT_ALLOWED,"旧个人查询接口只接受GET".into()))}
  let target=match kind{"me"|"settings"=>"/api/pan/account/profile","files"=>"/api/pan/files","shares"=>"/api/pan/shares","offline"=>"/api/pan/offline","orders"=>"/api/pan/billing/orders","subscription"=>"/api/pan/billing/summary","subscribe"=>"/api/pan/billing/plans","earnings"=>"/api/pan/paid/earnings","docs"=>"/admin/pan/api",_=>return Err(AppError::missing())};redirect(target,&i.params)
 }else if name=="user-vue3"||name.starts_with("user-vue3/"){redirect("/admin/pan/files",&i.params)
 }else if let Some(id)=name.strip_prefix("user/download/"){identifier(id)?;redirect(&format!("/d/{id}"),&i.params)
 }else if let Some(id)=original.strip_prefix("/admin/file-preview/"){identifier(id)?;redirect(&format!("/api/pan/moderation/review/{id}"),&i.params)
 }else if original.starts_with("/admin/file-preview-token/"){
  (StatusCode::GONE,Json(json!({"code":410,"msg":"审查凭据请通过已登录后台POST申请","replacement":"/api/pan/moderation/files/{fileId}/review-token"}))).into_response()
 }else if name=="batch_detection.php"{redirect("/api/pan/moderation/overview",&i.params)
 }else if name=="clean_zip.php"{
  let a=auth::actor(&app,&i.headers).await?;a.require("pan:manage:share:edit")?;
  if i.method!=Method::POST{return Err(AppError::bad("清理操作请使用POST"))}
  let before:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_zip_jobs WHERE cleaned_at IS NOT NULL").fetch_one(&app.pool).await?;
  crate::pan_shares::cleanup_expired(&app).await?;let after:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_zip_jobs WHERE cleaned_at IS NOT NULL").fetch_one(&app.pool).await?;
  crate::pan_operations::audit(&app,a.id(),"zip.cleanup","zip","expired","执行旧入口过期打包清理",json!({"cleaned":(after-before).max(0)})).await?;
  Json(json!({"code":0,"msg":"过期打包清理已执行","cleaned":(after-before).max(0)})).into_response()
 }else if name=="api_pack_info.php"{i.body["action"]=json!("pack_info");crate::pan_api::legacy_action(&app,&i).await?
 }else if ["check_file_status.php","check_file_status_simple.php","check_file_hash.php","ajax","ajax.php"].contains(&name.as_str()){
  if name.starts_with("check_file"){i.body["action"]=json!("info");}
  crate::pan_api::legacy_action(&app,&i).await?
 }else if name.starts_with("s/")&&name.ends_with("/pay"){
  if i.method!=Method::POST{return Err(AppError(StatusCode::METHOD_NOT_ALLOWED,"购买操作请使用POST".into()))}
  let code=name.trim_start_matches("s/").trim_end_matches("/pay");if code.is_empty()||code.len()>64||!code.bytes().all(|b|b.is_ascii_alphanumeric()){return Err(AppError::missing())}
  i.path="pan/pay/orders".into();i.body["kind"]=json!("share");i.body["ref"]=json!(code);
  if i.s("payType").is_empty(){i.body["payType"]=json!(i.s("type"));}if i.s("requestKey").is_empty(){i.body["requestKey"]=json!(auth::random_hex(16));}
  crate::pan_paid::public_api(&app,&i).await?.ok_or_else(AppError::missing)?
 }else{return Err(AppError::missing())};
 response.headers_mut().insert(header::CACHE_CONTROL,header::HeaderValue::from_static("no-store"));response.headers_mut().insert("x-rustpan-compat",header::HeaderValue::from_static("unified-rbac-v1"));Ok(response)
}
fn identifier(value:&str)->Result<()>{if !(32..=64).contains(&value.len())||!value.bytes().all(|b|b.is_ascii_hexdigit()){return Err(AppError::missing())}Ok(())}
#[cfg(test)]mod tests{use super::*;#[test]fn legacy_redirects_cannot_choose_an_external_destination(){let query=HashMap::from([("redirect".into(),"https://attacker.invalid".into()),("orderId".into(),"abc".into())]);let r=redirect(page("payment.php").unwrap(),&query);assert_eq!(r.headers()[header::LOCATION],"/admin/pan/billing?orderId=abc");assert!(page("https://attacker.invalid").is_none());}}

async fn upload_options(State(app):State<App>,headers:axum::http::HeaderMap)->Response{
 if headers.get(header::ORIGIN).and_then(|v|v.to_str().ok())!=Some(app.url.as_str()){return StatusCode::FORBIDDEN.into_response()}
 (StatusCode::NO_CONTENT,[(header::ACCESS_CONTROL_ALLOW_ORIGIN,app.url),(header::ACCESS_CONTROL_ALLOW_METHODS,"POST, OPTIONS".into()),(header::ACCESS_CONTROL_ALLOW_HEADERS,"Authorization, Content-Type, X-Pan-Upload-Token".into())]).into_response()
}
