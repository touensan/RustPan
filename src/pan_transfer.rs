//! Verified reverse-proxy acceleration; origin configuration never bypasses resource authorization.
use crate::{App,AppError,Input,Result,auth::{self,Actor},data,db};
use axum::{Json,body::Body,extract::{Request,State},http::{Method,StatusCode,HeaderValue,header},middleware::Next,response::{IntoResponse,Response}};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use std::time::Duration;
use subtle::ConstantTimeEq;
const PROBE:&[u8]=b"RustPan controlled transfer probe\nRustPan controlled transfer probe\n";

const UPLOAD_PREFIX: &str = "rpu_";
#[derive(Deserialize, Serialize)]
struct UploadGrant {
    session: String,
    audience: String,
    expires: i64,
    upload_id: Option<String>,
    handoff: Option<String>,
}

fn upload_error() -> AppError {
    AppError(StatusCode::UNAUTHORIZED, "高速上传凭证已失效，请从主站重新打开高速上传".into())
}

fn sign_grant(app: &App, grant: &UploadGrant) -> Result<String> {
    let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(grant).map_err(|_| upload_error())?);
    let signature = crate::pan_storage::hmac(&app.key, format!("rustpan:upload:v1:{payload}").as_bytes());
    Ok(format!("{UPLOAD_PREFIX}{payload}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

fn read_grant(app: &App, headers: &axum::http::HeaderMap) -> Result<Option<UploadGrant>> {
    let Some(token) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer rpu_")) else { return Ok(None); };
    if token.len() > 1024 { return Err(upload_error()); }
    let (payload, signature) = token.split_once('.').ok_or_else(upload_error)?;
    let provided = URL_SAFE_NO_PAD.decode(signature).map_err(|_| upload_error())?;
    let expected = crate::pan_storage::hmac(&app.key, format!("rustpan:upload:v1:{payload}").as_bytes());
    if !bool::from(expected.as_slice().ct_eq(&provided)) { return Err(upload_error()); }
    let bytes = URL_SAFE_NO_PAD.decode(payload).map_err(|_| upload_error())?;
    let grant: UploadGrant = serde_json::from_slice(&bytes).map_err(|_| upload_error())?;
    if grant.expires <= chrono::Utc::now().timestamp() { return Err(upload_error()); }
    Ok(Some(grant))
}

async fn upload_audience(app: &App) -> Result<String> {
    let host = origin(app, &db::scalar(&settings(app).await?["uploadBaseUrl"]))?;
    if host.is_empty() || host == app.url { return Err(upload_error()); }
    Ok(host)
}

pub(crate) async fn upload_actor(
    app: &App, headers: &axum::http::HeaderMap, part_id: Option<&str>,
) -> Result<Option<Actor>> {
    let Some(grant) = read_grant(app, headers)? else { return Ok(None); };
    if grant.handoff.is_some() || grant.audience != upload_audience(app).await?
        || grant.upload_id.as_deref().is_some_and(|id| Some(id) != part_id) {
        return Err(upload_error());
    }
    let mut actor = auth::actor_from_session_hash(app, &grant.session).await?;
    if actor.support_by.is_some() { return Err(AppError::forbidden()); }
    actor.require("pan:file:upload")?;
    crate::pan_accounts::require_bound_email(app, &actor).await?;
    let can_delete = actor.require("pan:file:delete").is_ok();
    actor.permissions.clear();
    actor.permissions.insert("pan:file:upload".into());
    if grant.upload_id.is_none() && can_delete { actor.permissions.insert("pan:file:delete".into()); }
    actor.roles.clear();
    actor.role_keys.clear();
    actor.menus.clear();
    actor.api_credential = true;
    Ok(Some(actor))
}

async fn issue_upload(app: &App, actor: &Actor, i: &Input) -> Result<Value> {
    actor.require("pan:file:upload")?;
    let raw = auth::bearer(&i.headers);
    if raw.is_empty() || actor.api_credential || actor.support_by.is_some() { return Err(AppError::forbidden()); }
    let audience = upload_audience(app).await?;
    let upload_id = i.body.get("uploadId").filter(|v| !v.is_null()).map(|v| v.as_str().unwrap_or(""));
    if let Some(id) = upload_id {
        if id.len() != 32 || !id.bytes().all(|v| v.is_ascii_hexdigit()) { return Err(AppError::missing()); }
        let owned: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pan_upload_sessions WHERE upload_id=? AND user_id=? AND status='open' AND expires_at>NOW())")
            .bind(id).bind(actor.id()).fetch_one(&app.pool).await?;
        if !owned { return Err(AppError::missing()); }
    }
    let grant = UploadGrant { session: auth::token_hash(&raw), audience,
        expires: chrono::Utc::now().timestamp()+300, upload_id: upload_id.map(str::to_owned),
        handoff: upload_id.is_none().then(|| auth::random_hex(16)) };
    Ok(data(json!({"token": sign_grant(app, &grant)?, "expiresInSeconds": 300})))
}

async fn exchange_upload(app: &App, i: &Input) -> Result<Value> {
    let mut grant = read_grant(app, &i.headers)?.ok_or_else(upload_error)?;
    let audience = upload_audience(app).await?;
    if grant.audience != audience || i.headers.get(header::ORIGIN)
        .and_then(|h| h.to_str().ok()) != Some(audience.as_str()) { return Err(upload_error()); }
    let handoff = grant.handoff.take().ok_or_else(upload_error)?;
    let actor = auth::actor_from_session_hash(app, &grant.session).await?;
    if actor.support_by.is_some() { return Err(AppError::forbidden()); }
    actor.require("pan:file:upload")?;
    crate::pan_accounts::require_bound_email(app, &actor).await?;
    sqlx::query("DELETE FROM pan_upload_handoff_used WHERE expires_at<=NOW() LIMIT 300").execute(&app.pool).await?;
    let consumed=sqlx::query("INSERT IGNORE INTO pan_upload_handoff_used(handoff_hash,expires_at) VALUES(?,DATE_ADD(NOW(),INTERVAL 5 MINUTE))")
        .bind(auth::token_hash(&handoff)).execute(&app.pool).await?.rows_affected();
    if consumed!=1 { return Err(upload_error()); }
    // The parent login session is checked on every upload request, including resume.
    grant.expires = chrono::Utc::now().timestamp()+12*60*60;
    Ok(data(json!({"token": sign_grant(app, &grant)?, "expiresInSeconds": 12*60*60})))
}
fn proof(app:&App,challenge:&str)->String{
 let mut key=[0u8;64];key[..32].copy_from_slice(&app.key);let inner:Vec<u8>=key.iter().map(|b|b^0x36).collect();let outer:Vec<u8>=key.iter().map(|b|b^0x5c).collect();
 let mut hash=Sha256::new();hash.update(inner);hash.update(b"rustpan-transfer-v1|");hash.update(app.url.as_bytes());hash.update(b"|");hash.update(challenge.as_bytes());let inside=hash.finalize();let mut hash=Sha256::new();hash.update(outer);hash.update(inside);hex::encode(hash.finalize())
}
async fn settings(app:&App)->Result<Value>{let row=db::one(&app.pool,"SELECT value_cipher FROM pan_account_setting WHERE setting_name='transfer'",&[]).await?;let mut value=match row["valueCipher"].as_str(){Some(s)=>crate::pan_accounts::unseal(app,"pan.setting.transfer",s)?,None=>json!({"uploadBaseUrl":"","downloadBaseUrl":""})};value["siteBaseUrl"]=json!(app.url);Ok(value)}
pub async fn download_base(app:&App)->Result<String>{let cfg=settings(app).await?;let value=db::scalar(&cfg["downloadBaseUrl"]);Ok(if value.is_empty(){app.url.clone()}else{value})}
pub fn content_url(base:&str,kind:&str,id:&str,extension:&str)->String{
 let ext=extension.trim().to_ascii_lowercase();
 if !ext.is_empty()&&ext.len()<=12&&ext.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()){
  format!("{base}/{kind}/{id}.{ext}")
 }else{format!("{base}/{kind}/{id}")}
}
pub async fn content_origins(app:&App)->Result<String>{
 let cfg=settings(app).await?;let mut values=vec!["'self'".to_string()];
 for key in ["uploadBaseUrl","downloadBaseUrl"]{let value=origin(app,&db::scalar(&cfg[key]))?;if !value.is_empty()&&!values.contains(&value){values.push(value);}}
 let delivery=origin(app,&crate::env("RUSTPAN_R2_DELIVERY_URL",""))?;
 if !delivery.is_empty()&&!values.contains(&delivery){values.push(delivery);}
 Ok(values.join(" "))
}
fn origin(app:&App,raw:&str)->Result<String>{
 if raw.is_empty(){return Ok(String::new())}let value=reqwest::Url::parse(raw).map_err(|_|AppError::bad("加速地址需为完整 HTTPS 站点域名"))?;
 let base=value.origin().ascii_serialization();if (!value.username().is_empty())||value.password().is_some()||value.query().is_some()||value.fragment().is_some()||value.path()!="/"||(value.scheme()!="https"&&base!=app.url){return Err(AppError::bad("加速地址只接受 HTTPS origin，不接受路径、认证信息或查询参数"))}Ok(base)
}
async fn client(app:&App,target:&reqwest::Url)->Result<reqwest::Client>{
 let own=target.origin().ascii_serialization()==app.url;let local=target.host_str().is_some_and(|h|matches!(h,"localhost"|"127.0.0.1"|"[::1]"));
 if own&&local{return reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(3)).timeout(Duration::from_secs(12)).build().map_err(|_|AppError::bad("传输检查初始化失败"))}
 crate::pan_offline::pinned_client(target).await
}
async fn probe(app:&App,base:&str,upload:bool)->Result<Value>{
 let base=if base.is_empty(){&app.url}else{base};let started=std::time::Instant::now();let nonce=auth::random_hex(32);
 let url=reqwest::Url::parse(&format!("{base}/api/pan/transfer/health?challenge={nonce}")).map_err(|_|AppError::bad("检查地址无效"))?;
 let http=client(app,&url).await?;let mut response=http.get(url).timeout(Duration::from_secs(12)).send().await.map_err(|_|AppError::bad("加速服务连接失败"))?;
 if response.status()!=StatusCode::OK{return Err(AppError::bad("加速域名没有转发到 RustPan 服务"))}let mut bytes=Vec::new();while let Some(chunk)=response.chunk().await.map_err(|_|AppError::bad("加速响应读取失败"))?{if bytes.len()+chunk.len()>16384{return Err(AppError::bad("加速响应超出限制"))}bytes.extend(chunk)}
 let value:Value=serde_json::from_slice(&bytes).map_err(|_|AppError::bad("加速响应格式无效"))?;use subtle::ConstantTimeEq;
 if !bool::from(db::scalar(&value["data"]["proof"]).as_bytes().ct_eq(proof(app,&nonce).as_bytes())){return Err(AppError::bad("加速域名不属于当前 RustPan 实例；不能转发账户凭据"))}
 let path=if upload{"/api/pan/uploads"}else{"/api/pan/transfer/probe"};let target=reqwest::Url::parse(&format!("{base}{path}")).map_err(|_|AppError::bad("检查地址无效"))?;let http=client(app,&target).await?;
 let response=http.request(Method::OPTIONS,target.clone()).header(header::ORIGIN,&app.url).header(header::ACCESS_CONTROL_REQUEST_METHOD,if upload{"PUT"}else{"GET"}).header(header::ACCESS_CONTROL_REQUEST_HEADERS,"authorization,content-type,x-pan-upload-token").timeout(Duration::from_secs(12)).send().await.map_err(|_|AppError::bad("跨域预检连接失败"))?;
 let allowed=response.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN).and_then(|h|h.to_str().ok());let methods=response.headers().get(header::ACCESS_CONTROL_ALLOW_METHODS).and_then(|h|h.to_str().ok()).unwrap_or("");
 if !response.status().is_success()||allowed!=Some(app.url.as_str())||!methods.contains(if upload{"PUT"}else{"GET"}){return Err(AppError::bad("加速域名未通过本站跨域预检"))}
 if !upload {let mut response=http.get(target).header(header::RANGE,"bytes=0-15").timeout(Duration::from_secs(12)).send().await.map_err(|_|AppError::bad("下载样例读取失败"))?;if response.status()!=StatusCode::PARTIAL_CONTENT{return Err(AppError::bad("加速下载未保留 Range 协议"))}let mut bytes=Vec::new();while let Some(chunk)=response.chunk().await.map_err(|_|AppError::bad("下载样例中断"))?{if bytes.len()+chunk.len()>16{return Err(AppError::bad("下载样例字节不匹配"))}bytes.extend(chunk)}if bytes!=PROBE[..16]{return Err(AppError::bad("下载样例内容不匹配"))}}
 Ok(json!({"ok":true,"origin":base,"latencyMs":started.elapsed().as_millis(),"checks":if upload{vec!["instance","preflight"]}else{vec!["instance","preflight","range-bytes"]}}))
}
pub async fn public_api(app:&App,i:&Input)->Result<Option<Response>>{
 let value=match(i.method.as_str(),i.path.as_str()){
  ("GET","pan/transfer/config")=>data(settings(app).await?),
  ("POST","pan/transfer/upload-exchange")=>exchange_upload(app,i).await?,
  ("GET","pan/transfer/health")=>{let challenge=i.s("challenge");if challenge.len()!=64||!challenge.bytes().all(|b|b.is_ascii_hexdigit()){return Err(AppError::bad("检查随机标识无效"))}data(json!({"service":"RustPan","proof":proof(app,&challenge)}))},
  ("GET"|"HEAD","pan/transfer/probe")=>{let range=i.headers.get(header::RANGE).and_then(|v|v.to_str().ok());if range.is_some()&&range!=Some("bytes=0-15"){return Err(AppError(StatusCode::RANGE_NOT_SATISFIABLE,"诊断样例仅接受bytes=0-15".into()))}let bytes=if range.is_some(){&PROBE[..16]}else{PROBE};let mut r=Body::from(if i.method==Method::HEAD{Vec::new()}else{bytes.to_vec()}).into_response();r.headers_mut().insert(header::CONTENT_TYPE,HeaderValue::from_static("application/octet-stream"));r.headers_mut().insert(header::CONTENT_LENGTH,bytes.len().to_string().parse().unwrap());r.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));if range.is_some(){*r.status_mut()=StatusCode::PARTIAL_CONTENT;r.headers_mut().insert(header::CONTENT_RANGE,format!("bytes 0-15/{}",PROBE.len()).parse().unwrap());}return Ok(Some(r))},
  _=>return Ok(None)};Ok(Some(Json(value).into_response()))
}
pub async fn handle(app:&App,a:&Actor,i:&Input)->Result<Option<Response>>{
 if i.method==Method::POST && i.path=="pan/transfer/upload-grant" {
  return Ok(Some(Json(issue_upload(app,a,i).await?).into_response()));
 }
 let Some(path)=i.path.strip_prefix("pan/manage/transfer/")else{return Ok(None)};if a.api_credential||a.support_by.is_some(){return Err(AppError::forbidden())}
 a.require("pan:manage:operations:view")?;let result=match(i.method.as_str(),path){
 ("GET","config")=>data(settings(app).await?),
 ("POST","auth-test")=>{a.superuser()?;app.gates.lock().unwrap().rate(format!("auth-probe:{}",a.id()),10)?;data(crate::pan_accounts::test_auth_configuration(app).await?)},
 ("POST","test")=>{a.superuser()?;app.gates.lock().unwrap().rate(format!("transfer-probe:{}",a.id()),10)?;let cfg=settings(app).await?;data(json!({"upload":probe(app,&db::scalar(&cfg["uploadBaseUrl"]),true).await?,"download":probe(app,&db::scalar(&cfg["downloadBaseUrl"]),false).await?}))},
 ("PUT","config")=>{a.require("pan:account:config:edit")?;a.superuser()?;let upload=origin(app,&i.s("uploadBaseUrl"))?;let download=origin(app,&i.s("downloadBaseUrl"))?;
 if !upload.is_empty(){probe(app,&upload,true).await?;}if !download.is_empty(){probe(app,&download,false).await?;}
 let value=json!({"uploadBaseUrl":upload,"downloadBaseUrl":download});let cipher=crate::pan_accounts::seal(app,"pan.setting.transfer",&value)?;let mut tx=app.pool.begin().await?;
 sqlx::query("INSERT INTO pan_account_setting(setting_name,value_cipher,updated_by) VALUES('transfer',?,?) ON DUPLICATE KEY UPDATE value_cipher=VALUES(value_cipher),updated_by=VALUES(updated_by)").bind(cipher).bind(a.id()).execute(&mut *tx).await?;
 crate::pan_operations::audit_tx(&mut tx,a.id(),"transfer.configure","setting","transfer","修改并验证传输加速配置",value).await?;tx.commit().await?;crate::ok()},
 _=>return Err(AppError::missing())};Ok(Some(Json(result).into_response()))
}
/// Only the canonical portal origin gets credential-capable upload CORS headers.
pub async fn cors(State(app):State<App>,request:Request,next:Next)->Response{
 let allowed=request.headers().get(header::ORIGIN).and_then(|v|v.to_str().ok())==Some(app.url.as_str());
 let scoped=request.uri().path().starts_with("/api/pan/");let preflight=request.method()==Method::OPTIONS&&scoped;
 let mut response=if preflight{if allowed{StatusCode::NO_CONTENT.into_response()}else{StatusCode::FORBIDDEN.into_response()}}else{next.run(request).await};
 if scoped&&allowed{response.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN,app.url.parse().unwrap());response.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_METHODS,HeaderValue::from_static("GET, HEAD, POST, PUT, PATCH, DELETE, OPTIONS"));response.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_HEADERS,HeaderValue::from_static("Authorization, Content-Type, X-Pan-Upload-Token, Range"));response.headers_mut().insert(header::ACCESS_CONTROL_EXPOSE_HEADERS,HeaderValue::from_static("Content-Length, Content-Range, Content-Disposition"));response.headers_mut().append(header::VARY,HeaderValue::from_static("Origin"));}
 response
}
