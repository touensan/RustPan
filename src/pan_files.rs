//! File-domain routes deliberately bypass the JSON dispatcher and public asset directory.
//! Durable upload leases, byte reservations and random logical IDs isolate user data.
#[path = "pan_compat_upload.rs"]
mod compat_upload;
#[path = "pan_file_settings.rs"]
mod settings;

pub fn compatibility_router() -> axum::Router<crate::App> {
    compat_upload::router()
}
use crate::{App, AppError, Result, auth, data};
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use chrono::{NaiveDateTime, Utc};
use futures_util::StreamExt;
use md5::Md5;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, MySql, MySqlPool, QueryBuilder, Transaction};
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    path::{Path as FsPath, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::{fs, io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt}, sync::Semaphore};
use tokio_util::io::ReaderStream;

const CHUNK_BYTES: i64 = 8 * 1024 * 1024;
const BUFFER_BYTES: usize = 128 * 1024;
const SESSION_HOURS: i64 = 24;
const WRITE_TIMEOUT: Duration = Duration::from_secs(600);
static WRITERS: OnceLock<Arc<Semaphore>> = OnceLock::new();
static LARGE_PART_WRITERS: OnceLock<Arc<Semaphore>> = OnceLock::new();

pub fn router() -> Router<App> {
    Router::new()
        .route("/pan/quota", get(quota))
        .route("/pan/upload-defaults", put(settings::save))
        .route("/pan/files/access-batch", post(settings::batch))
        .route("/pan/files", get(list_files))
        .route("/pan/files/batch", post(batch_files))
        .route("/pan/files/{id}", get(file_metadata).patch(rename_file))
        .route("/pan/files/{id}/download", get(download_file))
        .route("/pan/files/{id}/preview", get(preview_file))
        .route("/pan/uploads", post(create_upload))
        .route("/pan/uploads/instant", post(instant_upload))
        .route("/pan/uploads/{id}", get(upload_status).delete(cancel_upload))
        .route("/pan/uploads/{id}/parts/{index}", put(upload_part))
        .route("/pan/uploads/{id}/complete", post(complete_upload))
        .route("/pan/uploads/{id}/revoke", post(revoke_upload_file))
        .route("/pan/upload", post(single_upload))
        .route("/pan/anonymous/files/{id}", axum::routing::delete(delete_anonymous_file))
        // Raw Body extractors are streamed and explicitly byte-limited below; keep JSON small.
        .layer(DefaultBodyLimit::max(64 * 1024))
}

fn writers() -> Arc<Semaphore> {
    WRITERS.get_or_init(|| Arc::new(Semaphore::new(8))).clone()
}
fn large_part_writers() -> Arc<Semaphore> {
    LARGE_PART_WRITERS.get_or_init(|| Arc::new(Semaphore::new(2))).clone()
}
fn s3_chunk_bytes(size: i64) -> i64 {
    // Keep 8 MiB parts up to 64 GiB (<= 8192 parts), then scale in 8 MiB steps
    // so S3/R2 10,000-part limit supports multi-terabyte files while staying friendly to proxies.
    if size <= CHUNK_BYTES * 8192 {
        return CHUNK_BYTES;
    }
    let min_part = (size.saturating_add(9499)) / 9500;
    let aligned = ((min_part.saturating_add(CHUNK_BYTES - 1)) / CHUNK_BYTES).saturating_mul(CHUNK_BYTES);
    aligned.clamp(CHUNK_BYTES, 5 * 1024 * 1024 * 1024)
}
fn setting_bytes(name: &str, fallback: i64, min: i64, max: i64) -> i64 {
    std::env::var(name).ok().and_then(|v| v.parse::<i64>().ok())
        .filter(|n| *n >= min && *n <= max).unwrap_or(fallback)
}
fn max_file_bytes() -> i64 {
    setting_bytes("RUSTPAN_MAX_FILE_BYTES", 1024 * 1024 * 1024, 1, 8 * 1024 * 1024 * 1024)
}
fn staging_limit() -> i64 {
    setting_bytes("RUSTPAN_STAGING_MAX_BYTES", 5 * 1024 * 1024 * 1024, CHUNK_BYTES * 2, 1024 * 1024 * 1024 * 1024)
}
pub fn data_root() -> PathBuf {
    std::env::var_os("RUSTPAN_DATA_DIR").map(PathBuf::from).unwrap_or_else(||crate::install::state().join("pan"))
}
fn io_error(e: std::io::Error) -> AppError {
    tracing::warn!(error = %e, "pan file I/O failed");
    AppError(StatusCode::SERVICE_UNAVAILABLE, "文件存储暂不可用".into())
}
fn conflict(message: &str) -> AppError {
    AppError(StatusCode::CONFLICT, message.into())
}
fn valid_id(id: &str) -> Result<()> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
        return Err(AppError::missing());
    }
    Ok(())
}
fn content_path(relative: &str) -> Result<PathBuf> {
    let path = FsPath::new(relative);
    if path.is_absolute() || path.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(AppError::bad("存储对象路径无效"));
    }
    Ok(data_root().join(path))
}
fn clean_name(name: &str) -> Result<(String, String)> {
    let name = name.replace('\\', "/");
    let name = name.rsplit('/').next().unwrap_or("").trim();
    if name.is_empty() || name == "." || name == ".." || name.chars().count() > 180
        || name.chars().any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) {
        return Err(AppError::bad("文件名无效或超过 180 个字符"));
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if ext.len() > 24 || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(AppError::bad("文件扩展名无效"));
    }
    let token = if ext.is_empty() { "?" } else { &ext };
    let list = crate::env("RUSTPAN_UPLOAD_EXTENSIONS", "");
    let mode = crate::env("RUSTPAN_UPLOAD_EXTENSION_MODE", "blacklist");
    check_extension(token, &list, &mode)?;
    Ok((name.into(), ext))
}
fn check_extension(token: &str, list: &str, mode: &str) -> Result<()> {
    let allowed: HashSet<String> = list.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|v| !v.is_empty()).map(|v| v.trim_start_matches('.').to_ascii_lowercase()).collect();
    if mode == "whitelist" {
        if !allowed.contains(token) { return Err(AppError::bad("该扩展名不在上传白名单中")); }
    } else if allowed.contains(token) { return Err(AppError::bad("该扩展名禁止上传")); }
    Ok(())
}

#[derive(Clone)]
struct Identity { user_id: Option<i64>, principal: String, token_hash: Option<String> }
#[derive(FromRow)]
struct GroupQuota {
    group_id: i64, name: String, enabled: i8, allow_upload: i8, allow_delete: i8, allow_preview: i8,
    max_file_bytes: i64, max_storage_bytes: i64, max_active_uploads: i32, used_bytes: i64, reserved_bytes: i64,
    #[sqlx(default)] paid: bool,
    #[sqlx(default)] overage_cents_per_gib: i64,
    #[sqlx(default)] shared_space: bool,
    #[sqlx(default)] personal_used_bytes: i64,
    #[sqlx(default)] storage_pool: String,
    #[sqlx(default)] storage_driver: String,
}
const QUOTA_SQL: &str = "SELECT g.group_id,g.name,g.enabled,g.allow_upload,g.allow_delete,g.allow_preview,g.max_file_bytes,g.max_storage_bytes,g.max_active_uploads,s.used_bytes,s.reserved_bytes FROM pan_user_storage s JOIN pan_file_groups g ON g.group_id=s.group_id WHERE s.principal=?";
async fn ensure_account(app: &App, id: &Identity) -> Result<()> {
    sqlx::query("INSERT IGNORE INTO pan_user_storage(principal,user_id,group_id) VALUES(?,?,?)")
        .bind(&id.principal).bind(id.user_id).bind(if id.user_id.is_some() {1_i64} else {2_i64})
        .execute(&app.pool).await?;
    Ok(())
}
fn user_identity(actor: &auth::Actor) -> Identity {
    Identity { user_id: Some(actor.id()), principal: format!("u:{}", actor.id()), token_hash: None }
}
async fn group_quota(app: &App, principal: &str) -> Result<GroupQuota> {
    let mut tx=app.pool.begin().await?;let (q,_)=group_quota_in_tx(&mut tx,principal,false).await?;tx.commit().await?;Ok(q)
}
async fn group_quota_in_tx(tx:&mut Transaction<'_,MySql>,principal:&str,lock:bool)->Result<(GroupQuota,crate::pan_billing::Effective)>{
    let sql=if lock{format!("{QUOTA_SQL} FOR UPDATE")}else{QUOTA_SQL.into()};
    let mut q=sqlx::query_as::<_,GroupQuota>(&sql).bind(principal).fetch_one(&mut **tx).await?;
    let uid:Option<i64>=sqlx::query_scalar("SELECT user_id FROM pan_user_storage WHERE principal=?").bind(principal).fetch_one(&mut **tx).await?;
    let e=crate::pan_billing::effective_in_tx(tx,uid,q.group_id).await?;
    q.personal_used_bytes=q.used_bytes;
    q.group_id=e.group_id;q.name=e.name.clone();q.enabled=e.enabled;q.allow_upload=e.allow_upload;q.allow_delete=e.allow_delete;q.allow_preview=e.allow_preview;q.max_file_bytes=e.max_file_bytes;q.max_storage_bytes=e.max_storage_bytes;q.max_active_uploads=e.max_active_uploads;q.paid=e.paid;q.overage_cents_per_gib=e.overage_cents_per_gib;
    let target_pool = if e.paid {
        e.storage_pool.clone()
    } else {
        let mut pool = "free_local".to_owned();
        if let Some(id) = uid {
            let assigned: Option<String> = sqlx::query_scalar(
                "SELECT a.pool_key FROM pan_storage_assignment a JOIN sys_user u ON u.user_id=a.user_id WHERE a.user_id=? AND a.source='admin_test' AND a.expires_at>NOW() AND u.status='0' AND u.delete_time IS NULL",
            )
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
            if let Some(v) = assigned { pool = v; }
        }
        pool
    };
    q.storage_driver = crate::pan_storage::pool_driver_in_tx(tx, &target_pool).await?;
    q.storage_pool = target_pool;
    // Free-account files live in the shared temporary pool, but the 10 GiB
    // allowance and usage counters belong to the current account.
    if !e.paid{
        q.shared_space=true;
    }
    Ok((q,e))
}
async fn quota(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    if let Some(actor)=crate::pan_transfer::upload_actor(&app,&headers,None).await? {
        let id=user_identity(&actor);
        ensure_account(&app,&id).await?;
        let q=group_quota(&app,&id.principal).await?;
        return Ok(Json(data(json!({"maxFileBytes":effective_file_limit(&q),"paidEntitlement":q.paid,"uploadDefaults":settings::read(&app,actor.id()).await?.summary(),
            "canUpload":q.enabled==1&&q.allow_upload==1,"canDelete":q.allow_delete==1}))));
    }
    let actor = bound_actor(&app, &headers).await?;
    actor.require("pan:file:list")?;
    let id = user_identity(&actor);
    ensure_account(&app, &id).await?;
    let q = group_quota(&app, &id.principal).await?;
    let balance:Option<i64>=sqlx::query_scalar("SELECT balance_cents FROM pan_wallet WHERE user_id=?").bind(actor.id()).fetch_optional(&app.pool).await?;
    Ok(Json(data(json!({"groupId":q.group_id,"groupName":q.name,"usedBytes":q.used_bytes,
        "reservedBytes":q.reserved_bytes,"storageBytes":q.max_storage_bytes,"personalUsedBytes":q.personal_used_bytes,
        "maxFileBytes":effective_file_limit(&q),"unlimitedFileSize":is_s3_unlimited(&q),
        "storagePool":q.storage_pool,"storageDriver":q.storage_driver,
        "canUpload":q.enabled==1&&q.allow_upload==1,
        "canDelete":q.allow_delete==1,"canPreview":q.allow_preview==1,"chunkBytes":CHUNK_BYTES,
        "paidEntitlement":q.paid,"uploadDefaults":settings::read(&app,actor.id()).await?.summary(),"sharedSpace":q.shared_space,"temporarySpace":q.shared_space,"overageCentsPerGib":q.overage_cents_per_gib,"balanceCents":balance.unwrap_or(0),
        "canPurchaseOverage":q.paid&&q.overage_cents_per_gib>0,
        "anonymousUploadEnabled":crate::env("RUSTPAN_ANONYMOUS_UPLOAD","false")=="true"}))))
}
fn is_s3_unlimited(q: &GroupQuota) -> bool {
    q.storage_driver == "s3" && q.max_file_bytes == 0
}
fn effective_file_limit(q: &GroupQuota) -> i64 {
    if q.storage_driver == "s3" {
        if q.max_file_bytes > 0 { q.max_file_bytes.min(crate::pan_storage::S3_OBJECT_LIMIT) } else { 0 }
    } else if q.max_file_bytes > 0 {
        max_file_bytes().min(q.max_file_bytes)
    } else {
        max_file_bytes()
    }
}
fn file_size_allowed(q: &GroupQuota, size: i64) -> bool {
    if size <= 0 { return false; }
    if q.storage_driver == "s3" {
        size <= crate::pan_storage::S3_OBJECT_LIMIT && (q.max_file_bytes == 0 || size <= q.max_file_bytes)
    } else {
        size <= effective_file_limit(q)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadInput { name: String, size: i64, sha256: Option<String>, md5: Option<String>, max_overage_cents: Option<i64>, visibility:Option<String>, extraction_code:Option<String> }
#[derive(Clone, FromRow)]
struct Session {
    upload_id: String, principal: String, user_id: Option<i64>, token_hash: Option<String>, upload_ip:Option<String>, upload_ip_location:String, name: String,
    extension: String, expected_bytes: i64, expected_sha256: Option<String>, expected_md5: Option<String>,
    chunk_bytes: i64, part_count: i32, received_bytes: i64, status: String, completed_file_id: Option<String>,
    expires_at: NaiveDateTime,
    max_overage_cents: i64,
    target_visibility:Option<String>,target_password_hash:Option<String>,
    storage_pool: String,
    remote_object_path: Option<String>,
    remote_upload_id: Option<String>,
}
#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct Part { part_index: i32, byte_size: i64, sha256: String, #[serde(skip)] part_path: String, #[serde(skip)] remote_etag: Option<String> }
struct RemoteMultipartGuard { app: App, pool_key: String, object_path: String, upload_id: String, armed: bool }
impl Drop for RemoteMultipartGuard {
    fn drop(&mut self) {
        if self.armed {
            let app = self.app.clone(); let pool = self.pool_key.clone(); let path = self.object_path.clone(); let uid = self.upload_id.clone();
            tokio::spawn(async move { let _ = crate::pan_storage::abort_s3_multipart(&app, &pool, &path, &uid).await; });
        }
    }
}
fn normalize_digest(value: Option<String>, len: usize) -> Result<Option<String>> {
    match value.filter(|s| !s.is_empty()) {
        Some(value) if value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit()) => Ok(Some(value.to_ascii_lowercase())),
        Some(_) => Err(AppError::bad("文件摘要格式无效")),
        None => Ok(None),
    }
}
async fn create_upload(State(app): State<App>, ConnectInfo(peer):ConnectInfo<SocketAddr>, headers: HeaderMap, Json(input): Json<UploadInput>) -> Result<Json<Value>> {
    let ip=crate::request_context::client_ip(peer,&headers);
    let (session, token) = new_session(&app, &headers, input, false, Some(ip)).await?;
    Ok(Json(data(session_json(&session, token.as_deref(), vec![]))))
}
async fn instant_upload(State(app):State<App>,ConnectInfo(peer):ConnectInfo<SocketAddr>,headers:HeaderMap,Json(input):Json<UploadInput>)->Result<Json<Value>>{
    let actor=upload_bound_actor(&app,&headers,None).await?;actor.require("pan:file:upload")?;
    let result=try_instant_upload(&app,&headers,input,Some(crate::request_context::client_ip(peer,&headers))).await?;
    Ok(Json(data(result.unwrap_or_else(||json!({"matched":false,"instant":false})))))
}
async fn try_instant_upload(app:&App,headers:&HeaderMap,input:UploadInput,upload_ip:Option<IpAddr>)->Result<Option<Value>>{
    // Knowing another user's digest never grants the right to reference their object.
    if !headers.contains_key(header::AUTHORIZATION){return Ok(None);}
    let actor=upload_bound_actor(app,headers,None).await?;actor.require("pan:file:upload")?;
    let sha=normalize_digest(input.sha256.clone(),64)?.unwrap_or_default();
    let md5=normalize_digest(input.md5.clone(),32)?.unwrap_or_default();
    if sha.is_empty()&&md5.is_empty(){return Ok(None);}
    clean_name(&input.name)?;
    let source=sqlx::query_as::<_,FileAccess>(&format!("SELECT {FILE_COLUMNS} FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.user_id=? AND f.deleted_at IS NULL AND f.security_status IN('normal','approved') AND NOT EXISTS(SELECT 1 FROM pan_moderation_jobs j WHERE j.file_id=f.file_id AND j.status IN('queued','processing','retry_wait','repair_wait')) AND o.sha256 IS NOT NULL AND o.digest_state='sha256_verified' AND o.read_only=0 AND f.byte_size=? AND (?='' OR o.sha256=?) AND (?='' OR o.md5=?) ORDER BY f.created_at DESC,f.file_id DESC LIMIT 1"))
        .bind(actor.id()).bind(input.size).bind(&sha).bind(&sha).bind(&md5).bind(&md5).fetch_optional(&app.pool).await?;
    let Some(source)=source else{return Ok(None);};
    if crate::pan_storage::select_pool(app,Some(actor.id())).await?!=source.storage_pool{return Ok(None);}
    let prepared=crate::pan_storage::prepare_reference(app,Some(actor.id()),&source).await?;
    let (session,_)=new_session(app,headers,input,false,upload_ip).await?;
    let result=async{
        let lease=lease_session(app,&session).await?;
        commit_prepared(app,&session,&lease,&prepared,Some(&source.file_id)).await
    }.await;
    match result{Ok(mut value)=>{value["matched"]=json!(true);value["instant"]=json!(true);value["uploadId"]=json!(session.upload_id);Ok(Some(value))},Err(error)=>{let _=close_session(app,&session,"canceled").await;Err(error)}}
}
async fn new_session(app: &App, headers: &HeaderMap, input: UploadInput, single: bool, upload_ip:Option<IpAddr>) -> Result<(Session, Option<String>)> {
    let upload_id = auth::random_hex(16);
    let (identity, token) = if headers.contains_key(header::AUTHORIZATION) {
        let actor = if let Some(actor) = crate::pan_transfer::upload_actor(app, headers, None).await? {
            if input.max_overage_cents.unwrap_or_default() != 0 {
                return Err(AppError(StatusCode::FORBIDDEN, "请从主站确认额外存储费用".into()));
            }
            actor
        } else {
            bound_actor(app, headers).await?
        };
        actor.require("pan:file:upload")?;
        (user_identity(&actor), None)
    } else {
        if crate::env("RUSTPAN_ANONYMOUS_UPLOAD", "false") != "true" {
            return Err(AppError(StatusCode::UNAUTHORIZED, "请登录后上传文件".into()));
        }
        let token = auth::random_hex(32);
        (Identity { user_id: None, principal: format!("g:{upload_id}"), token_hash: Some(auth::token_hash(&token)) }, Some(token))
    };
    new_session_for_identity(app,input,single,upload_id,identity,token,upload_ip.map(|ip|ip.to_string())).await
}
async fn new_session_for_identity(app:&App,input:UploadInput,single:bool,upload_id:String,identity:Identity,token:Option<String>,upload_ip:Option<String>)->Result<(Session,Option<String>)>{
    let (name, extension) = clean_name(&input.name)?;
    if input.size <= 0 { return Err(AppError::bad("文件为空或大小无效")); }
    let defaults = match identity.user_id {
        Some(uid) => settings::read(app,uid).await?,
        None => settings::Defaults::default(),
    };
    let inherit_visibility = input.visibility.is_none() && defaults.visibility.is_some();
    let default_visibility=if identity.user_id.is_some(){"private"}else{"public"};let mut target_visibility=input.visibility.as_deref().or(defaults.visibility.as_deref()).unwrap_or(default_visibility).trim().to_owned();
    if !["public","hidden","private"].contains(&target_visibility.as_str())||identity.user_id.is_none()&&target_visibility=="private"{return Err(AppError::bad("上传可见性无效"));}
    let target_password_hash=if input.extraction_code.is_none(){defaults.hash}else if let Some(code)=input.extraction_code.filter(|v|!v.is_empty()){
        if !(4..=32).contains(&code.chars().count())||code.chars().any(char::is_control){return Err(AppError::bad("提取码需4至32个字符"));}
        Some(auth::hash_access_code(app,code,12).await?)
    }else{None};
    let sha256 = normalize_digest(input.sha256, 64)?;
    let md5 = normalize_digest(input.md5, 32)?;
    ensure_account(app, &identity).await?;
    let pre_q = group_quota(app, &identity.principal).await?;
    if pre_q.enabled != 1 || pre_q.allow_upload != 1 { return Err(AppError::forbidden()); }
    if !file_size_allowed(&pre_q, input.size) { return Err(AppError::bad("文件超过当前用户组单文件上限")); }
    let mut remote_guard: Option<RemoteMultipartGuard> = None;
    let mut remote_pool = String::new();
    let mut remote_object_path: Option<String> = None;
    let mut remote_upload_id: Option<String> = None;
    if pre_q.storage_driver == "s3" && !single {
        let (obj_path, r_uid) = crate::pan_storage::begin_s3_multipart(app, identity.user_id, &pre_q.storage_pool, &upload_id, input.size).await?;
        remote_guard = Some(RemoteMultipartGuard { app: app.clone(), pool_key: pre_q.storage_pool.clone(), object_path: obj_path.clone(), upload_id: r_uid.clone(), armed: true });
        remote_pool = pre_q.storage_pool.clone();
        remote_object_path = Some(obj_path);
        remote_upload_id = Some(r_uid);
    } else {
        fs::create_dir_all(data_root().join("sessions")).await.map_err(io_error)?;
    }
    let disk_available = if remote_upload_id.is_some() { i64::MAX } else { available_disk_bytes(data_root()).await? };
    let mut tx = app.pool.begin().await?;
    let reserved: i64 = sqlx::query_scalar("SELECT staging_reserved_bytes FROM pan_storage_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
    let active_global:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_upload_sessions WHERE status='open'").fetch_one(&mut *tx).await?;
    if active_global>=500 {return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"上传任务队列已满，请稍后重试".into()));}
    let (q,e) = group_quota_in_tx(&mut tx,&identity.principal,true).await?;
    // Files placed in unpaid public-benefit storage are always discoverable
    // after moderation. Older clients cannot bypass this server-side policy.
    if !e.paid || e.storage_pool=="free_local" {
        if inherit_visibility && target_visibility!="public" { return Err(AppError::bad("当前存储不支持已设置的默认可见性，请先调整上传默认设置")); }
        target_visibility="public".into();
    }
    if q.enabled != 1 || q.allow_upload != 1 { return Err(AppError::forbidden()); }
    if !file_size_allowed(&q, input.size) { return Err(AppError::bad("文件超过当前用户组单文件上限")); }
    let use_s3_direct = remote_upload_id.is_some() && q.storage_driver == "s3" && q.storage_pool == remote_pool;
    if remote_upload_id.is_some() && !use_s3_direct {
        return Err(conflict("套餐或存储池状态刚发生变化，请重试上传"));
    }
    let maximum=input.max_overage_cents.unwrap_or(0);
    if !(0..=1_000_000).contains(&maximum){return Err(AppError::bad("上传费用上限必须为 0–1000000 分"));}
    let estimate=crate::pan_billing::quote_overage(&e,q.used_bytes.saturating_add(q.reserved_bytes),input.size)?;
    if estimate>maximum{return Err(AppError::bad(&format!("预计新增空间费用 {:.2} 元，超过本次确认上限，请重新确认后上传",estimate as f64/100.0)));}
    if estimate>0{let balance:Option<i64>=sqlx::query_scalar("SELECT balance_cents FROM pan_wallet WHERE user_id=?").bind(identity.user_id).fetch_optional(&mut *tx).await?;if balance.unwrap_or(0)<estimate{return Err(AppError::bad("余额不足以支付本次新增空间，请先充值"));}}
    let active: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pan_upload_sessions WHERE principal=? AND status='open'")
        .bind(&identity.principal).fetch_one(&mut *tx).await?;
    if active >= i64::from(q.max_active_uploads.clamp(1, 32)) { return Err(conflict("未完成上传过多，请完成或取消现有任务")); }
    let staging_needed = if use_s3_direct { 0 } else { input.size.saturating_mul(2) };
    let next_reserved = reserved.saturating_add(staging_needed);
    if !use_s3_direct && (next_reserved > staging_limit() || next_reserved.saturating_add(20 * 1024 * 1024 * 1024) > disk_available) {
        return Err(AppError(StatusCode::INSUFFICIENT_STORAGE, "服务器上传暂存空间不足，请稍后重试".into()));
    }
    let chunk_bytes = if single { input.size } else if use_s3_direct { s3_chunk_bytes(input.size) } else { CHUNK_BYTES };
    let parts = ((input.size + chunk_bytes - 1) / chunk_bytes) as i32;
    let expires_at = (Utc::now() + chrono::Duration::hours(SESSION_HOURS)).naive_utc();
    let upload_location=String::new();
    let session_pool = if use_s3_direct { q.storage_pool.clone() } else { String::new() };
    sqlx::query("INSERT INTO pan_upload_sessions(upload_id,principal,user_id,token_hash,upload_ip,upload_ip_location,name,extension,expected_bytes,expected_sha256,expected_md5,chunk_bytes,part_count,expires_at,staging_reserved_bytes,max_overage_cents,target_visibility,target_password_hash,storage_pool,remote_object_path,remote_upload_id) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&upload_id).bind(&identity.principal).bind(identity.user_id).bind(&identity.token_hash).bind(&upload_ip).bind(&upload_location)
        .bind(&name).bind(&extension).bind(input.size).bind(&sha256).bind(&md5).bind(chunk_bytes).bind(parts).bind(expires_at).bind(staging_needed).bind(maximum).bind(&target_visibility).bind(&target_password_hash).bind(&session_pool).bind(&remote_object_path).bind(&remote_upload_id).execute(&mut *tx).await?;
    if staging_needed > 0 {
        sqlx::query("UPDATE pan_storage_budget SET staging_reserved_bytes=? WHERE budget_id=1").bind(next_reserved).execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE pan_user_storage SET reserved_bytes=reserved_bytes+? WHERE principal=?").bind(input.size).bind(&identity.principal).execute(&mut *tx).await?;
    event(&mut tx, identity.user_id, &identity.principal, None, Some(&upload_id), "upload.create", if use_s3_direct { "mode=s3_direct" } else { "" }).await?;
    tx.commit().await?;
    if let Some(mut guard) = remote_guard { guard.armed = false; }
    if let Some(ip)=upload_ip.clone(){queue_ip_location(app,&upload_id,&ip).await;}
    Ok((Session { upload_id, principal: identity.principal, user_id: identity.user_id, token_hash: identity.token_hash, upload_ip, upload_ip_location:upload_location,
        name, extension, expected_bytes: input.size, expected_sha256: sha256, expected_md5: md5, chunk_bytes,
        part_count: parts, received_bytes: 0, status: "open".into(), completed_file_id: None, expires_at, max_overage_cents:maximum,target_visibility:Some(target_visibility),target_password_hash,
        storage_pool: session_pool, remote_object_path, remote_upload_id }, token))
}
fn public_upload_ip(raw:&str)->Option<IpAddr>{
    let ip=raw.parse::<IpAddr>().ok()?;
    let blocked=match ip{
        IpAddr::V4(v)=>v.is_private()||v.is_loopback()||v.is_link_local()||v.is_broadcast()||v.is_documentation()||v.is_unspecified()||v.is_multicast(),
        IpAddr::V6(v)=>v.is_loopback()||v.is_unspecified()||v.is_multicast()||v.is_unique_local()||v.is_unicast_link_local(),
    };
    (!blocked).then_some(ip)
}
fn location_text(value:&Value)->String{
    fn pick(value:&Value,paths:&[&[&str]])->String{
        for path in paths{
            let mut current=value;
            for key in *path{current=&current[*key];}
            if let Some(text)=current.as_str().map(str::trim).filter(|v|!v.is_empty()){return text.chars().take(60).collect();}
        }String::new()
    }
    let country=pick(value,&[&["data","country","name"],&["country"]]);
    let region=pick(value,&[&["data","subdivision","name"],&["data","subdivision"],&["region"]]);
    let city=pick(value,&[&["data","city"],&["city"]]);
    let network=pick(value,&[&["data","as","name"],&["connection","isp"],&["connection","org"]]);
    [country,region,city,network].into_iter().filter(|v|!v.is_empty()).collect::<Vec<_>>().join(" · ").chars().take(160).collect()
}
async fn queue_ip_location(app:&App,upload_id:&str,raw_ip:&str){
    let endpoint=crate::env("RUSTPAN_IP_LOOKUP_URL","");
    if !endpoint.starts_with("https://"){return;}
    let Some(ip)=public_upload_ip(raw_ip) else{return};
    let ip=ip.to_string();
    let cached:Option<String>=sqlx::query_scalar("SELECT location FROM pan_ip_location_cache WHERE ip_address=? AND status='success' AND expires_at>NOW()")
        .bind(&ip).fetch_optional(&app.pool).await.ok().flatten();
    if let Some(location)=cached{
        let _=sqlx::query("UPDATE pan_upload_sessions SET upload_ip_location=? WHERE upload_id=?").bind(location).bind(upload_id).execute(&app.pool).await;
        return;
    }
    let _=sqlx::query("INSERT INTO pan_ip_location_cache(ip_address,status,attempts) VALUES(?,'pending',0) ON DUPLICATE KEY UPDATE status=IF(expires_at IS NULL OR expires_at<NOW(),'pending',status)")
        .bind(&ip).execute(&app.pool).await;
    let app=app.clone();let upload_id=upload_id.to_owned();
    tokio::spawn(async move{
        let client=match reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(3)).timeout(Duration::from_secs(6)).build(){Ok(v)=>v,Err(_)=>return};
        let result=async{
            let url=reqwest::Url::parse_with_params(&endpoint,&[("ip",ip.as_str())]).ok()?;
            let response=client.get(url).send().await.ok()?;
            if !response.status().is_success(){return None}
            let value=response.json::<Value>().await.ok()?;
            let location=location_text(&value);
            (!location.is_empty()).then_some(location)
        }.await;
        if let Some(location)=result{
            let _=sqlx::query("UPDATE pan_ip_location_cache SET location=?,provider='geo_cn',status='success',attempts=attempts+1,expires_at=DATE_ADD(NOW(),INTERVAL 30 DAY) WHERE ip_address=?").bind(&location).bind(&ip).execute(&app.pool).await;
            let _=sqlx::query("UPDATE pan_upload_sessions SET upload_ip_location=? WHERE upload_id=?").bind(&location).bind(&upload_id).execute(&app.pool).await;
            let _=sqlx::query("UPDATE pan_files SET upload_ip_location=? WHERE upload_ip=? AND upload_ip_location=''").bind(&location).bind(&ip).execute(&app.pool).await;
        }else{
            let _=sqlx::query("UPDATE pan_ip_location_cache SET status='failed',attempts=attempts+1,expires_at=DATE_ADD(NOW(),INTERVAL 1 DAY) WHERE ip_address=?").bind(&ip).execute(&app.pool).await;
        }
    });
}
pub(crate) async fn available_disk_bytes(root: PathBuf) -> Result<i64> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    static PROBES: OnceLock<Arc<Semaphore>> = OnceLock::new();
    let permit = PROBES.get_or_init(|| Arc::new(Semaphore::new(2))).clone()
        .try_acquire_owned().map_err(|_| AppError(StatusCode::SERVICE_UNAVAILABLE,"存储容量检查繁忙".into()))?;
    let task = tokio::task::spawn_blocking(move || {
        // Probe only the configured storage path. Enumerating all disks can touch unrelated
        // FUSE/R2 mounts. Keep the permit inside the blocking task even when its caller times out.
        let _permit = permit;
        let path = CString::new(root.as_os_str().as_bytes()).map_err(|_|AppError::bad("存储路径包含无效字符"))?;
        let mut stat = MaybeUninit::<libc::statvfs>::uninit();
        // SAFETY: CString is NUL terminated and alive for this synchronous call; stat points to
        // writable storage of exactly libc::statvfs's layout and is read only after return 0.
        let result = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
        if result != 0 { return Err(io_error(std::io::Error::last_os_error())); }
        // SAFETY: a successful statvfs call initialized every field read below.
        let stat = unsafe { stat.assume_init() };
        let unit = if stat.f_frsize == 0 { stat.f_bsize } else { stat.f_frsize } as u64;
        Ok((stat.f_bavail as u64).saturating_mul(unit).min(i64::MAX as u64) as i64)
    });
    tokio::time::timeout(Duration::from_secs(2), task).await
        .map_err(|_|AppError(StatusCode::SERVICE_UNAVAILABLE,"存储容量检查超时".into()))?
        .map_err(|_|AppError::bad("存储容量检查失败"))?
}
fn upload_token(headers: &HeaderMap) -> Option<String> {
    headers.get("x-pan-upload-token").and_then(|v| v.to_str().ok())
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())).map(auth::token_hash)
}
async fn get_session(app: &App, headers: &HeaderMap, id: &str, part_write: bool) -> Result<Session> {
    valid_id(id)?;
    let session = sqlx::query_as::<_, Session>("SELECT * FROM pan_upload_sessions WHERE upload_id=?")
        .bind(id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)?;
    if let Some(user_id) = session.user_id {
        let actor = upload_bound_actor(app, headers, part_write.then_some(id)).await?;
        actor.require("pan:file:upload")?;
        if actor.id() != user_id { return Err(AppError::missing()); }
    } else {
        if session.token_hash.is_none() || upload_token(headers) != session.token_hash { return Err(AppError::missing()); }
        if session.expires_at <= Utc::now().naive_utc() { return Err(AppError(StatusCode::GONE,"游客上传凭证已过期".into())); }
    }
    Ok(session)
}
fn session_json(s: &Session, token: Option<&str>, parts: Vec<Part>) -> Value {
    let mut value = json!({"uploadId":s.upload_id,"name":s.name,"size":s.expected_bytes,
        "chunkBytes":s.chunk_bytes,"partCount":s.part_count,"receivedBytes":s.received_bytes,
        "status":s.status,"fileId":s.completed_file_id,"expiresAt":s.expires_at,"parts":parts,
        "partConcurrency":part_concurrency(s.part_count),"maxOverageCents":s.max_overage_cents,"targetVisibility":s.target_visibility,"passwordRequired":s.target_password_hash.is_some()});
    if let Some(token) = token { value["uploadToken"] = json!(token); }
    value
}
fn part_concurrency(parts:i32)->i32{if parts>=8{4}else if parts>=2{2}else{1}}
async fn upload_status(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap) -> Result<Json<Value>> {
    let session = get_session(&app, &headers, &id, false).await?;
    let parts = sqlx::query_as::<_, Part>("SELECT part_index,byte_size,sha256,part_path,remote_etag FROM pan_upload_parts WHERE upload_id=? ORDER BY part_index")
        .bind(&id).fetch_all(&app.pool).await?;
    let mut value=session_json(&session,None,parts);
    if session.completed_file_id.is_some(){let delivery=completed_file(&app,&session).await?;if let Some(map)=delivery.as_object(){for(key,item)in map{value[key]=item.clone();}}
        if let Some(file_id)=session.completed_file_id.as_ref(){let summaries=crate::pan_moderation::security_summaries(&app,&[file_id.clone()],crate::pan_moderation::SummaryAudience::Owner).await?;value["securitySummary"]=summaries.get(file_id).cloned().unwrap_or(Value::Null);}}
    Ok(Json(data(value)))
}

// Cancellation of a request drops this guard; stale leases also expire after a crash.
struct Lease { pool: MySqlPool, upload_id: String, token: String, temporary: Option<PathBuf> }
impl Lease {
    async fn release(&mut self)->Result<()> {
        sqlx::query("UPDATE pan_upload_sessions SET lease_token=NULL,lease_until=NULL WHERE upload_id=? AND lease_token=?")
            .bind(&self.upload_id).bind(&self.token).execute(&self.pool).await?;
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let pool = self.pool.clone(); let id = self.upload_id.clone(); let token = self.token.clone();
        let path = self.temporary.take();
        tokio::spawn(async move {
            if let Some(path) = path { let _ = fs::remove_file(path).await; }
            let _ = sqlx::query("UPDATE pan_upload_sessions SET lease_token=NULL,lease_until=NULL WHERE upload_id=? AND lease_token=?")
                .bind(id).bind(token).execute(&pool).await;
        });
    }
}
async fn lease_session(app: &App, s: &Session) -> Result<Lease> {
    if s.status != "open" || s.expires_at <= Utc::now().naive_utc() { return Err(conflict("上传已完成、取消或过期")); }
    let token = auth::random_hex(16);
    let changed = sqlx::query("UPDATE pan_upload_sessions SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 15 MINUTE) WHERE upload_id=? AND status='open' AND expires_at>NOW() AND (lease_token IS NULL OR lease_until<NOW())")
        .bind(&token).bind(&s.upload_id).execute(&app.pool).await?.rows_affected();
    if changed != 1 { return Err(conflict("该上传正在处理另一分片，请稍后重试")); }
    Ok(Lease { pool: app.pool.clone(), upload_id: s.upload_id.clone(), token, temporary: None })
}
async fn upload_part(State(app): State<App>, Path((id, index)): Path<(String, i32)>, headers: HeaderMap, body: Body) -> Result<Json<Value>> {
    let session = get_session(&app, &headers, &id, true).await?;
    let part = write_part(&app, &session, index, body).await?;
    Ok(Json(data(json!({"uploadId":id,"partIndex":part.part_index,"size":part.byte_size,"sha256":part.sha256}))))
}
async fn write_part(app: &App, s: &Session, index: i32, body: Body) -> Result<Part> {
    if index < 0 || index >= s.part_count { return Err(AppError::bad("分片索引无效")); }
    let _permit = writers().try_acquire_owned().map_err(|_| AppError(StatusCode::TOO_MANY_REQUESTS,"上传繁忙，请稍后重试".into()))?;
    // Parts are independent immutable files. The session lease is reserved for merge/cleanup;
    // requiring one lease per part serialized the browser's entire upload and wasted bandwidth.
    let writable:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_upload_sessions WHERE upload_id=? AND status='open' AND expires_at>NOW() AND (lease_token IS NULL OR lease_until<NOW())")
        .bind(&s.upload_id).fetch_one(&app.pool).await?;
    if writable!=1{return Err(conflict("上传正在完成或清理，请稍后重试"));}
    let expected = s.chunk_bytes.min(s.expected_bytes - i64::from(index) * s.chunk_bytes);
    if let (Some(remote_path), Some(remote_upload_id)) = (s.remote_object_path.as_deref(), s.remote_upload_id.as_deref()) {
        let _large_permit = if expected > 16 * 1024 * 1024 {
            Some(large_part_writers().try_acquire_owned().map_err(|_| AppError(StatusCode::TOO_MANY_REQUESTS,"大文件分片上传繁忙，请稍后重试".into()))?)
        } else { None };
        let compute_md5 = s.part_count == 1;
        let (size, digest, single_md5, payload) = tokio::time::timeout(WRITE_TIMEOUT, async {
            let mut stream = body.into_data_stream();
            let mut size = 0_i64;
            let mut checked = 0_i64;
            let mut sha = Sha256::new();
            let mut md5 = compute_md5.then(Md5::new);
            let mut buf = Vec::with_capacity(expected.min(64 * 1024 * 1024) as usize);
            while let Some(chunk) = tokio::time::timeout(Duration::from_secs(60), stream.next()).await
                .map_err(|_| AppError(StatusCode::REQUEST_TIMEOUT,"上传超时，请重试当前分片".into()))? {
                let bytes: Bytes = chunk.map_err(|_| AppError::bad("上传连接中断"))?;
                size = size.checked_add(bytes.len() as i64).ok_or_else(|| AppError::bad("分片过大"))?;
                if size > expected { return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"分片实际字节超过约定大小".into())); }
                if size - checked >= 1024 * 1024 {
                    let alive:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_upload_sessions WHERE upload_id=? AND status='open' AND expires_at>NOW() AND (lease_token IS NULL OR lease_until<NOW())")
                        .bind(&s.upload_id).fetch_one(&app.pool).await?;
                    if alive!=1 {return Err(conflict("上传已取消或过期"));}
                    checked = size;
                }
                sha.update(&bytes);
                if let Some(m) = md5.as_mut() { m.update(&bytes); }
                buf.extend_from_slice(&bytes);
            }
            if size != expected { return Err(AppError::bad("分片实际字节与约定大小不一致")); }
            Ok::<_,AppError>((size, hex::encode(sha.finalize()), md5.map(|m| hex::encode(m.finalize())), buf))
        }).await.map_err(|_| AppError(StatusCode::REQUEST_TIMEOUT,"上传总时长超过限制".into()))??;
        let etag = tokio::time::timeout(WRITE_TIMEOUT, crate::pan_storage::upload_s3_part(
            app, &s.storage_pool, remote_path, remote_upload_id, index + 1, payload, &digest,
        )).await.map_err(|_| AppError(StatusCode::REQUEST_TIMEOUT,"远端存储分片写入超时，请重试当前分片".into()))??;
        let part_meta = single_md5.map(|m| format!("s3md5:{m}")).unwrap_or_default();
        let mut tx = app.pool.begin().await?;
        let status: Option<String> = sqlx::query_scalar("SELECT status FROM pan_upload_sessions WHERE upload_id=? AND expires_at>NOW() AND (lease_token IS NULL OR lease_until<NOW()) FOR UPDATE")
            .bind(&s.upload_id).fetch_optional(&mut *tx).await?;
        if status.as_deref() != Some("open") { return Err(conflict("上传已取消或过期")); }
        sqlx::query("INSERT INTO pan_upload_parts(upload_id,part_index,byte_size,sha256,part_path,remote_etag) VALUES(?,?,?,?,?,?) ON DUPLICATE KEY UPDATE byte_size=VALUES(byte_size),sha256=VALUES(sha256),part_path=VALUES(part_path),remote_etag=VALUES(remote_etag)")
            .bind(&s.upload_id).bind(index).bind(size).bind(&digest).bind(&part_meta).bind(&etag).execute(&mut *tx).await?;
        sqlx::query("UPDATE pan_upload_sessions SET received_bytes=(SELECT COALESCE(SUM(byte_size),0) FROM pan_upload_parts WHERE upload_id=?) WHERE upload_id=?")
            .bind(&s.upload_id).bind(&s.upload_id).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(Part { part_index: index, byte_size: size, sha256: digest, part_path: part_meta, remote_etag: Some(etag) });
    }
    let relative = format!("sessions/{}/{}-{}.part", s.upload_id, index, auth::random_hex(16));
    let path = content_path(&relative)?;
    fs::create_dir_all(path.parent().unwrap()).await.map_err(io_error)?;
    let mut temporary=PartTemporary(Some(path.clone()));
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(&path).await.map_err(io_error)?;
    let result = tokio::time::timeout(WRITE_TIMEOUT, async {
        let mut stream = body.into_data_stream();
        let mut size = 0_i64;
        let mut checked = 0_i64;
        let mut digest = Sha256::new();
        while let Some(chunk) = tokio::time::timeout(Duration::from_secs(60), stream.next()).await
            .map_err(|_| AppError(StatusCode::REQUEST_TIMEOUT,"上传超时，请重试当前分片".into()))? {
            let bytes: Bytes = chunk.map_err(|_| AppError::bad("上传连接中断"))?;
            size = size.checked_add(bytes.len() as i64).ok_or_else(|| AppError::bad("分片过大"))?;
            if size > expected { return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"分片实际字节超过约定大小".into())); }
            if size-checked>=1024*1024 {
                let alive:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_upload_sessions WHERE upload_id=? AND status='open' AND expires_at>NOW() AND (lease_token IS NULL OR lease_until<NOW())")
                    .bind(&s.upload_id).fetch_one(&app.pool).await?;
                if alive!=1 {return Err(conflict("上传已取消或过期"));}
                checked=size;
            }
            out.write_all(&bytes).await.map_err(io_error)?;
            digest.update(&bytes);
        }
        if size != expected { return Err(AppError::bad("分片实际字节与约定大小不一致")); }
        out.sync_all().await.map_err(io_error)?;
        Ok::<_,AppError>((size, hex::encode(digest.finalize())))
    }).await.map_err(|_| AppError(StatusCode::REQUEST_TIMEOUT,"上传总时长超过限制".into()))??;
    drop(out);
    fs::File::open(path.parent().unwrap()).await.map_err(io_error)?.sync_all().await.map_err(io_error)?;
    let (size, digest) = result;
    let mut tx = app.pool.begin().await?;
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM pan_upload_sessions WHERE upload_id=? AND expires_at>NOW() AND (lease_token IS NULL OR lease_until<NOW()) FOR UPDATE")
        .bind(&s.upload_id).fetch_optional(&mut *tx).await?;
    if status.as_deref() != Some("open") { return Err(conflict("上传已取消或过期")); }
    let old: Option<String> = sqlx::query_scalar("SELECT part_path FROM pan_upload_parts WHERE upload_id=? AND part_index=?")
        .bind(&s.upload_id).bind(index).fetch_optional(&mut *tx).await?;
    sqlx::query("INSERT INTO pan_upload_parts(upload_id,part_index,byte_size,sha256,part_path,remote_etag) VALUES(?,?,?,?,?,NULL) ON DUPLICATE KEY UPDATE byte_size=VALUES(byte_size),sha256=VALUES(sha256),part_path=VALUES(part_path),remote_etag=NULL")
        .bind(&s.upload_id).bind(index).bind(size).bind(&digest).bind(&relative).execute(&mut *tx).await?;
    sqlx::query("UPDATE pan_upload_sessions SET received_bytes=(SELECT COALESCE(SUM(byte_size),0) FROM pan_upload_parts WHERE upload_id=?) WHERE upload_id=?")
        .bind(&s.upload_id).bind(&s.upload_id).execute(&mut *tx).await?;
    temporary.0 = None;
    // An uncertain COMMIT must not remove a possibly referenced part. Orphan cleanup reclaims it.
    tx.commit().await?;
    if let Some(old) = old { if let Ok(path) = content_path(&old) { let _ = fs::remove_file(path).await; } }
    Ok(Part { part_index: index, byte_size: size, sha256: digest, part_path: relative, remote_etag: None })
}

struct PartTemporary(Option<PathBuf>);
impl Drop for PartTemporary {
    fn drop(&mut self) { if let Some(path)=self.0.take(){tokio::spawn(async move{let _=fs::remove_file(path).await;});} }
}

async fn complete_upload(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap) -> Result<Json<Value>> {
    let session = get_session(&app, &headers, &id, false).await?;
    Ok(Json(data(finish_upload(&app, &session).await?)))
}
async fn single_upload(State(app): State<App>, ConnectInfo(peer):ConnectInfo<SocketAddr>, Query(input): Query<UploadInput>, headers: HeaderMap, body: Body) -> Result<Json<Value>> {
    let (s, token) = new_session(&app, &headers, input, true, Some(crate::request_context::client_ip(peer,&headers))).await?;
    let result = async {
        write_part(&app, &s, 0, body).await?;
        finish_upload(&app, &s).await
    }.await;
    match result {
        Ok(mut value) => {
            value["uploadId"] = json!(s.upload_id);
            if let Some(token) = token { value["uploadToken"] = json!(token); }
            Ok(Json(data(value)))
        }
        Err(err) => { let _ = close_session(&app, &s, "canceled").await; Err(err) }
    }
}
async fn finish_upload(app: &App, s: &Session) -> Result<Value> {
    // A response lost after COMMIT must return the same logical file, never bill twice.
    if s.status == "completed" { return completed_file(app, s).await; }
    let _permit = writers().try_acquire_owned().map_err(|_| AppError(StatusCode::TOO_MANY_REQUESTS,"上传繁忙，请稍后重试".into()))?;
    let mut lease = lease_session(app, s).await?;
    let parts = sqlx::query_as::<_, Part>("SELECT part_index,byte_size,sha256,part_path,remote_etag FROM pan_upload_parts WHERE upload_id=? ORDER BY part_index")
        .bind(&s.upload_id).fetch_all(&app.pool).await?;
    if parts.len() != s.part_count as usize { return Err(conflict("分片尚未完整上传")); }
    if let (Some(remote_path), Some(remote_upload_id)) = (s.remote_object_path.as_deref(), s.remote_upload_id.as_deref()) {
        let mut s3_parts = Vec::with_capacity(parts.len());
        let mut total = 0_i64;
        for (index, part) in parts.iter().enumerate() {
            if part.part_index != index as i32 { return Err(conflict("分片索引不连续")); }
            let expected = s.chunk_bytes.min(s.expected_bytes - index as i64 * s.chunk_bytes);
            if part.byte_size != expected { return Err(conflict("分片实体大小不一致，请重传该分片")); }
            let etag = part.remote_etag.as_deref().filter(|v| !v.is_empty()).ok_or_else(|| conflict("远端分片标识缺失，请重传该分片"))?;
            s3_parts.push((index as i32 + 1, etag.to_owned()));
            total = total.checked_add(part.byte_size).ok_or_else(|| conflict("文件总字节溢出"))?;
        }
        if total != s.expected_bytes { return Err(conflict("文件总字节校验失败")); }
        let (sha_opt, md5_val): (Option<String>, String) = if parts.len() == 1 {
            let single_sha = parts[0].sha256.clone();
            let single_md5 = parts[0].part_path.strip_prefix("s3md5:").filter(|v| v.len() == 32).map(str::to_owned).unwrap_or_else(|| single_sha[..32].to_owned());
            if s.expected_sha256.as_deref().is_some_and(|v| v != single_sha) || s.expected_md5.as_deref().is_some_and(|v| v != single_md5) {
                return Err(AppError::bad("完整文件摘要校验失败，请重新上传"));
            }
            (Some(single_sha), single_md5)
        } else {
            let composite = if let Some(client_md5) = s.expected_md5.as_deref().filter(|v| v.len() == 32) {
                client_md5.to_owned()
            } else {
                let mut m = Md5::new();
                for part in &parts { m.update(part.sha256.as_bytes()); }
                hex::encode(m.finalize())
            };
            (None, composite)
        };
        let renewed=sqlx::query("UPDATE pan_upload_sessions SET lease_until=DATE_ADD(NOW(),INTERVAL 15 MINUTE) WHERE upload_id=? AND lease_token=? AND status='open' AND expires_at>NOW() AND lease_until>NOW()")
            .bind(&s.upload_id).bind(&lease.token).execute(&app.pool).await?.rows_affected();
        if renewed!=1{return Err(conflict("上传已取消或会话租约失效"));}
        let prepared = tokio::time::timeout(WRITE_TIMEOUT, crate::pan_storage::complete_s3_multipart(
            app, &s.storage_pool, remote_path, remote_upload_id, &s3_parts, s.expected_bytes, sha_opt.as_deref(), &md5_val,
        )).await.map_err(|_| AppError(StatusCode::REQUEST_TIMEOUT,"远端存储合并超时，可重试完成上传".into()))??;
        return commit_prepared(app, s, &lease, &prepared, None).await;
    }
    prune_session_orphans(app,s).await?;
    let merged = data_root().join("sessions").join(&s.upload_id).join(format!("merge-{}.tmp", auth::random_hex(16)));
    lease.temporary = Some(merged.clone());
    let (sha, md5) = tokio::time::timeout(WRITE_TIMEOUT, merge_parts(s, &parts, &merged)).await
        .map_err(|_| AppError(StatusCode::REQUEST_TIMEOUT,"文件合并超时".into()))??;
    if s.expected_sha256.as_deref().is_some_and(|v| v != sha) || s.expected_md5.as_deref().is_some_and(|v| v != md5) {
        return Err(AppError::bad("完整文件摘要校验失败，请重新上传"));
    }
    if crate::pan_moderation::upload_contains_qr(&merged).await {
        lease.release().await?;
        close_session(app,s,"canceled").await?;
        return Err(AppError(StatusCode::UNPROCESSABLE_ENTITY,crate::pan_moderation::QR_REJECT_REASON.into()));
    }
    // Renew after the bounded merge, then keep object preparation shorter than this lease.
    // The storage module owns pool selection, independent hash verification and GC protection.
    let renewed=sqlx::query("UPDATE pan_upload_sessions SET lease_until=DATE_ADD(NOW(),INTERVAL 15 MINUTE) WHERE upload_id=? AND lease_token=? AND status='open' AND expires_at>NOW() AND lease_until>NOW()")
        .bind(&s.upload_id).bind(&lease.token).execute(&app.pool).await?.rows_affected();
    if renewed!=1{return Err(conflict("上传已取消或会话租约失效"));}
    let prepared=tokio::time::timeout(WRITE_TIMEOUT,crate::pan_storage::prepare_upload(app,s.user_id,&merged,&sha,&md5,s.expected_bytes)).await
        .map_err(|_|AppError(StatusCode::REQUEST_TIMEOUT,"存储写入超时，可重试完成上传".into()))??;
    commit_prepared(app,s,&lease,&prepared,None).await
}
// At most existing parts plus one incoming part/merge may occupy a session's 2x
// reservation. Failed deletions/uncertain commits must be resolved before another write.
async fn prune_session_orphans(app:&App,s:&Session)->Result<()>{
    let referenced:HashSet<String>=sqlx::query_scalar::<_,String>("SELECT part_path FROM pan_upload_parts WHERE upload_id=?")
        .bind(&s.upload_id).fetch_all(&app.pool).await?.into_iter().collect();
    let mut entries=match fs::read_dir(data_root().join("sessions").join(&s.upload_id)).await{Ok(entries)=>entries,Err(error)if error.kind()==std::io::ErrorKind::NotFound=>return Ok(()),Err(error)=>return Err(io_error(error))};
    let mut inspected=0;
    while let Some(entry)=entries.next_entry().await.map_err(io_error)?{
        inspected+=1;if inspected>2000{return Err(conflict("上传暂存残留过多，请取消后重新上传"));}
        let relative=format!("sessions/{}/{}",s.upload_id,entry.file_name().to_string_lossy());
        if referenced.contains(&relative){continue;}
        fs::remove_file(entry.path()).await.map_err(io_error)?;
    }
    Ok(())
}
async fn commit_prepared(app:&App,s:&Session,lease:&Lease,prepared:&crate::pan_storage::PreparedObject,source:Option<&str>)->Result<Value>{
    let mut tx = app.pool.begin().await?;
    sqlx::query("SELECT budget_id FROM pan_storage_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
    let (q,e) = group_quota_in_tx(&mut tx,&s.principal,true).await?;
    let current = sqlx::query_as::<_, Session>("SELECT * FROM pan_upload_sessions WHERE upload_id=? FOR UPDATE").bind(&s.upload_id).fetch_one(&mut *tx).await?;
    if current.status == "completed" { tx.rollback().await?; return completed_file(app, &current).await; }
    if current.status != "open" || current.expires_at <= Utc::now().naive_utc() { return Err(conflict("上传已取消或过期")); }
    let valid_lease:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_upload_sessions WHERE upload_id=? AND lease_token=? AND lease_until>NOW()")
        .bind(&s.upload_id).bind(&lease.token).fetch_one(&mut *tx).await?;
    if valid_lease!=1{return Err(conflict("上传会话租约失效，请重试"));}
    if q.enabled != 1 || q.allow_upload != 1 || !file_size_allowed(&q, s.expected_bytes) { return Err(AppError::forbidden()); }
    let charge=crate::pan_billing::quote_overage(&e,q.used_bytes,s.expected_bytes)?;
    if charge>current.max_overage_cents{return Err(AppError::bad("实际空间费用超过本次确认上限，请取消并重新创建上传"));}
    crate::pan_storage::validate_prepared_pool_in_tx(&mut tx,s.user_id,&e,prepared.object_id).await?;
    if let Some(source)=source{
        let valid:Option<(Option<i64>,Option<NaiveDateTime>,String,i64)>=sqlx::query_as("SELECT user_id,deleted_at,security_status,object_id FROM pan_files WHERE file_id=? FOR UPDATE").bind(source).fetch_optional(&mut *tx).await?;
        if !valid.is_some_and(|(uid,deleted,status,id)|uid==s.user_id&&deleted.is_none()&&["normal","approved"].contains(&status.as_str())&&id==prepared.object_id){return Err(conflict("秒传来源发生变化，请重新上传"));}
    }
    let object_id=prepared.lock_for_reference(&mut tx).await?;
    crate::pan_billing::charge_upload_in_tx(&mut tx,s.user_id,&s.upload_id,&e,q.used_bytes,s.expected_bytes).await?;
    let file_id = auth::random_hex(16);
    // Access and review progress are independent. Keep the existing paid worker priority.
    if (!e.paid || e.storage_pool=="free_local") && matches!(s.target_visibility.as_deref(),Some("hidden"|"private")) {
        return Err(conflict("存储权益已变化，无法按原可见性保存"));
    }
    let visibility=if !e.paid||e.storage_pool=="free_local"{"public"}else{s.target_visibility.as_deref().unwrap_or("private")};
    let async_moderation: i8 = if e.paid { 1 } else { 0 };
    let initial_security = "normal";
    sqlx::query("INSERT INTO pan_files(file_id,principal,user_id,object_id,source_upload_id,upload_ip,upload_ip_location,name,extension,byte_size,visibility,security_status,async_moderation,delete_token_hash) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&file_id).bind(&s.principal).bind(s.user_id).bind(object_id).bind(&s.upload_id).bind(&current.upload_ip).bind(&current.upload_ip_location).bind(&s.name).bind(&s.extension)
        .bind(s.expected_bytes).bind(visibility).bind(initial_security).bind(async_moderation).bind(&s.token_hash).execute(&mut *tx).await?;
    // Apply inexpensive upload rules before a public link can be served.
    crate::pan_moderation::check_upload_rules(&mut tx,&file_id).await?;
    // Queue in the same commit as the logical file so async AI review starts promptly.
    sqlx::query("INSERT INTO pan_moderation_jobs(file_id,status,requested_by,next_attempt_at) VALUES(?,'queued',?,NOW())")
        .bind(&file_id).bind(s.user_id).execute(&mut *tx).await?;
    if s.target_password_hash.is_some(){sqlx::query("INSERT INTO pan_file_access(file_id,password_hash) VALUES(?,?)").bind(&file_id).bind(&s.target_password_hash).execute(&mut *tx).await?;}
    sqlx::query("UPDATE pan_objects SET ref_count=ref_count+1,updated_at=NOW() WHERE object_id=?").bind(object_id).execute(&mut *tx).await?;
    sqlx::query("UPDATE pan_user_storage SET used_bytes=used_bytes+?,reserved_bytes=GREATEST(0,reserved_bytes-?) WHERE principal=?")
        .bind(s.expected_bytes).bind(s.expected_bytes).bind(&s.principal).execute(&mut *tx).await?;
    sqlx::query("UPDATE pan_upload_sessions SET status='completed',completed_file_id=?,received_bytes=expected_bytes,lease_token=NULL,lease_until=NULL WHERE upload_id=?")
        .bind(&file_id).bind(&s.upload_id).execute(&mut *tx).await?;
    event(&mut tx, s.user_id, &s.principal, Some(&file_id), Some(&s.upload_id), "upload.complete", "已入后台审核队列").await?;
    tx.commit().await?;
    // Persisted references protect the object after the preparation lease is released.
    // A release error must not report a committed upload as failed; Drop and TTL can recover it.
    if prepared.release().await.is_err(){tracing::warn!("committed upload object lease release deferred");}
    // Keep the staging reservation until actual deletion succeeds, including after a crash.
    if cleanup_closed_session(app,&s.upload_id).await.is_err(){tracing::warn!("committed upload staging cleanup deferred");}
    completed_file(app,s).await
}
async fn merge_parts(s: &Session, parts: &[Part], merged: &FsPath) -> Result<(String,String)> {
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(merged).await.map_err(io_error)?;
    let mut sha = Sha256::new(); let mut md5 = Md5::new(); let mut total = 0_i64;
    let mut buffer = vec![0_u8; BUFFER_BYTES];
    for (index, part) in parts.iter().enumerate() {
        if part.part_index != index as i32 { return Err(conflict("分片索引不连续")); }
        let expected = s.chunk_bytes.min(s.expected_bytes - index as i64 * s.chunk_bytes);
        let path = content_path(&part.part_path)?;
        let stat = fs::symlink_metadata(&path).await.map_err(io_error)?;
        if !stat.is_file() || stat.len() != expected as u64 || part.byte_size != expected { return Err(conflict("分片实体大小不一致，请重传该分片")); }
        let mut input = fs::File::open(path).await.map_err(io_error)?;
        let mut part_sha = Sha256::new(); let mut copied = 0_i64;
        loop {
            let n = input.read(&mut buffer).await.map_err(io_error)?;
            if n == 0 { break; }
            copied += n as i64; total += n as i64;
            if copied > expected || total > s.expected_bytes { return Err(conflict("实际文件超过约定大小")); }
            out.write_all(&buffer[..n]).await.map_err(io_error)?;
            sha.update(&buffer[..n]); md5.update(&buffer[..n]); part_sha.update(&buffer[..n]);
        }
        if copied != expected || hex::encode(part_sha.finalize()) != part.sha256 { return Err(conflict("分片完整性校验失败，请重传该分片")); }
    }
    if total != s.expected_bytes { return Err(conflict("文件总字节校验失败")); }
    out.sync_all().await.map_err(io_error)?;
    Ok((hex::encode(sha.finalize()), hex::encode(md5.finalize())))
}
async fn completed_file(app: &App, s: &Session) -> Result<Value> {
    let row: Option<(String,String,String,i64,Option<String>,String,String,String,i64)> = sqlx::query_as("SELECT f.file_id,f.name,f.extension,f.byte_size,o.sha256,o.md5,f.security_status,f.visibility,CAST(IF(a.password_hash IS NULL,0,1) AS SIGNED) FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id LEFT JOIN pan_file_access a ON a.file_id=f.file_id WHERE f.source_upload_id=? AND f.principal=?")
        .bind(&s.upload_id).bind(&s.principal).fetch_optional(&app.pool).await?;
    let (id,name,extension,size,sha,md5,status,visibility,password_required) = row.ok_or_else(|| conflict("上传已完成，文件之后已被彻底删除"))?;
    let charged:Option<i64>=sqlx::query_scalar("SELECT -delta_cents FROM pan_wallet_ledger WHERE user_id=? AND event_key=?").bind(s.user_id).bind(format!("upload:{}",s.upload_id)).fetch_optional(&app.pool).await?;
    let content_allowed=["normal","approved"].contains(&status.as_str());
    let direct_ready=content_allowed&&["public","hidden"].contains(&visibility.as_str())&&password_required==0;
    let base=crate::pan_transfer::download_base(app).await?;
    let summaries=crate::pan_moderation::security_summaries(app,&[id.clone()],crate::pan_moderation::SummaryAudience::Owner).await?;
    let download_url=if !content_allowed{Value::Null}else if direct_ready{json!(crate::pan_transfer::content_url(&base,"d",&id,&extension))}else{json!(format!("{}/d/{}",app.url,id))};
    let preview_url=if !content_allowed{Value::Null}else if direct_ready{json!(crate::pan_transfer::content_url(&base,"v",&id,&extension))}else{json!(format!("{}/v/{}",app.url,id))};
    Ok(json!({"fileId":id,"name":name,"size":size,"sha256":sha,"md5":md5,"securityStatus":status,"asyncModeration":summaries.get(&id).is_some_and(|v|v["asyncModeration"]==true),"securitySummary":summaries.get(&id).cloned().unwrap_or(Value::Null),"contentAllowed":content_allowed,"referenceAllowed":content_allowed,"visibility":visibility,"passwordRequired":password_required==1,"detailUrl":format!("{}/f/{}",app.url,id),"downloadUrl":download_url,"previewUrl":preview_url,"chargedCents":charged.unwrap_or(0)}))
}
async fn cancel_upload(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap) -> Result<Json<Value>> {
    let s = get_session(&app, &headers, &id, false).await?;
    close_session(&app, &s, "canceled").await?;
    Ok(Json(data(json!({"uploadId":id,"status":if s.status=="completed" {"completed"} else {"canceled"}}))))
}
async fn close_session(app: &App, s: &Session, status: &str) -> Result<()> {
    let mut tx = app.pool.begin().await?;
    sqlx::query("SELECT budget_id FROM pan_storage_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
    sqlx::query("SELECT principal FROM pan_user_storage WHERE principal=? FOR UPDATE").bind(&s.principal).fetch_one(&mut *tx).await?;
    let (current,current_bytes):(String,i64) = sqlx::query_as("SELECT status,expected_bytes FROM pan_upload_sessions WHERE upload_id=? FOR UPDATE").bind(&s.upload_id).fetch_one(&mut *tx).await?;
    if current == "open" {
        sqlx::query("UPDATE pan_upload_sessions SET status=? WHERE upload_id=?")
            .bind(status).bind(&s.upload_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE pan_user_storage SET reserved_bytes=GREATEST(0,reserved_bytes-?) WHERE principal=?")
            .bind(current_bytes).bind(&s.principal).execute(&mut *tx).await?;
        event(&mut tx,s.user_id,&s.principal,None,Some(&s.upload_id),"upload.close",status).await?;
    }
    tx.commit().await?;
    if current != "completed" { cleanup_closed_session(app,&s.upload_id).await?; }
    Ok(())
}

/// Claim a closed session only after its writer has released its lease. The
/// persistent per-session amount is released exactly once, after disk removal.
async fn cleanup_closed_session(app:&App,id:&str)->Result<bool>{
    let token=auth::random_hex(16);
    let claimed=sqlx::query("UPDATE pan_upload_sessions SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 15 MINUTE) WHERE upload_id=? AND status<>'open' AND (staging_reserved_bytes>0 OR cleaned_at IS NULL) AND (lease_token IS NULL OR lease_until IS NULL OR lease_until<NOW())")
        .bind(&token).bind(id).execute(&app.pool).await?.rows_affected();
    if claimed!=1{return Ok(false);}
    let _lease=Lease{pool:app.pool.clone(),upload_id:id.into(),token:token.clone(),temporary:None};
    let remote_meta:Option<(String,String,Option<String>,Option<String>)>=sqlx::query_as("SELECT status,storage_pool,remote_object_path,remote_upload_id FROM pan_upload_sessions WHERE upload_id=? AND lease_token=?")
        .bind(id).bind(&token).fetch_optional(&app.pool).await?;
    if let Some((status,pool_key,Some(obj_path),Some(r_uid))) = remote_meta {
        if status != "completed" && !pool_key.is_empty() {
            crate::pan_storage::abort_s3_multipart(app, &pool_key, &obj_path, &r_uid).await?;
        }
    }
    match fs::remove_dir_all(data_root().join("sessions").join(id)).await{
        Ok(())=>(),Err(error)if error.kind()==std::io::ErrorKind::NotFound=>(),Err(error)=>return Err(io_error(error)),
    }
    let mut tx=app.pool.begin().await?;
    let budget:i64=sqlx::query_scalar("SELECT staging_reserved_bytes FROM pan_storage_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
    let reserved:Option<i64>=sqlx::query_scalar("SELECT staging_reserved_bytes FROM pan_upload_sessions WHERE upload_id=? AND status<>'open' AND lease_token=? FOR UPDATE")
        .bind(id).bind(&token).fetch_optional(&mut *tx).await?;
    let Some(reserved)=reserved else{return Ok(false);};
    // Refuse to subtract from other sessions if the global ledger is inconsistent.
    if reserved<0||budget<reserved{return Err(conflict("暂存预算需要一致性修复，已保留清理记录"));}
    sqlx::query("DELETE FROM pan_upload_parts WHERE upload_id=?").bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE pan_storage_budget SET staging_reserved_bytes=staging_reserved_bytes-? WHERE budget_id=1")
        .bind(reserved).execute(&mut *tx).await?;
    sqlx::query("UPDATE pan_upload_sessions SET staging_reserved_bytes=0,cleaned_at=NOW(),lease_token=NULL,lease_until=NULL WHERE upload_id=? AND lease_token=?")
        .bind(id).bind(&token).execute(&mut *tx).await?;
    tx.commit().await?;Ok(true)
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileAccess {
    pub file_id: String, pub user_id: Option<i64>, pub principal: String, pub object_id: i64,
    pub name: String, pub extension: String, pub byte_size: i64, pub visibility: String,
    pub security_status: String, pub sha256: Option<String>, pub md5: String, pub storage_pool: String,
    pub upload_ip: Option<String>, pub upload_ip_location: String,
    #[serde(skip)] pub object_path: String,
    pub deleted_at: Option<NaiveDateTime>, pub created_at: NaiveDateTime, pub updated_at: NaiveDateTime,
}
const FILE_COLUMNS: &str = "f.file_id,f.user_id,f.principal,f.object_id,f.name,f.extension,f.byte_size,f.visibility,f.security_status,o.sha256,o.md5,o.storage_pool,f.upload_ip,f.upload_ip_location,o.object_path,f.deleted_at,f.created_at,f.updated_at";
#[derive(Clone, Copy)]
pub enum FilePurpose { Metadata, Download, Preview }
pub async fn access_file(app: &App, actor: &auth::Actor, id: &str, purpose: FilePurpose) -> Result<FileAccess> {
    valid_id(id)?;
    let row = sqlx::query_as::<_, FileAccess>(&format!("SELECT {FILE_COLUMNS} FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=?"))
        .bind(id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)?;
    let own = row.user_id == Some(actor.id());
    let permission = match (own, purpose) {
        (true,FilePurpose::Metadata) => "pan:file:list", (false,FilePurpose::Metadata) => "pan:manage:file:list",
        (true,_) => "pan:file:download", (false,_) => "pan:manage:file:download",
    };
    actor.require(permission)?;
    if !matches!(purpose, FilePurpose::Metadata) {
        if row.deleted_at.is_some() { return Err(AppError(StatusCode::GONE,"文件已删除".into())); }
        ensure_content_allowed(&row)?;
        if matches!(purpose, FilePurpose::Preview) {
            let group = group_quota(app, &row.principal).await?;
            if group.enabled != 1 || group.allow_preview != 1 { return Err(AppError::forbidden()); }
        }
    }
    Ok(row)
}
pub fn ensure_content_allowed(file: &FileAccess) -> Result<()> {
    match file.security_status.as_str() {
        "normal" | "approved" => Ok(()),
        "blocked" => Err(AppError(StatusCode::GONE,"文件已因安全原因下架".into())),
        _ => Err(AppError(StatusCode::LOCKED,"文件正在等待安全审核，暂不可下载或预览".into())),
    }
}
fn is_local_content_pool(pool:&str)->bool {
    matches!(pool,"free_local"|"paid_local") || pool.strip_prefix("review_").is_some_and(|key|key.len()==20&&key.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))
}
pub fn local_object_path(file: &FileAccess) -> Result<PathBuf> {
    if !is_local_content_pool(&file.storage_pool) { return Err(AppError::bad("此存储池不是本地文件池")); }
    if file.storage_pool.starts_with("review_") && !file.object_path.starts_with(&format!("objects/{}/",file.storage_pool)) { return Err(AppError::forbidden()); }
    content_path(&file.object_path)
}
async fn file_metadata(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap) -> Result<Json<Value>> {
    let actor = bound_actor(&app,&headers).await?;
    let row=access_file(&app,&actor,&id,FilePurpose::Metadata).await?;let own=row.user_id==Some(actor.id());let ready=matches!(row.security_status.as_str(),"normal"|"approved");
    let summaries=crate::pan_moderation::security_summaries(&app,&[id.clone()],if own{crate::pan_moderation::SummaryAudience::Owner}else{crate::pan_moderation::SummaryAudience::Reviewer}).await?;
    let ready=ready&&summaries.get(&id).is_none_or(|summary|summary["storageUnavailable"]!=true);
    let profiles=crate::pan_storage::lifecycle_profiles(&app,&[row.object_id]).await?;
    let mut value=serde_json::to_value(&row).unwrap_or(Value::Null);value["securitySummary"]=summaries.get(&id).cloned().unwrap_or(Value::Null);value["storageProfile"]=profiles.get(&row.object_id).cloned().unwrap_or(Value::Null);value["contentAllowed"]=json!(ready);value["referenceAllowed"]=json!(ready);
    Ok(Json(data(value)))
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct FileQuery { page_num: Option<u32>, page_size: Option<u32>, keyword: Option<String>, status: Option<String>, extension: Option<String>, scope: Option<String>, sort:Option<String>, user_id:Option<i64> }
async fn list_files(State(app): State<App>, headers: HeaderMap, Query(q): Query<FileQuery>) -> Result<Json<Value>> {
    let actor = bound_actor(&app,&headers).await?;
    let all = q.scope.as_deref() == Some("all");
    actor.require(if all {"pan:manage:file:list"} else {"pan:file:list"})?;
    let page = q.page_num.unwrap_or(1).clamp(1, 1_000_000);
    let size = q.page_size.unwrap_or(10).clamp(1, 200);
    let sort=q.sort.as_deref().unwrap_or("latest");
    let queue_sort=matches!(sort,"queue_next"|"queue_last");
    if queue_sort&&(!all||q.status.as_deref()!=Some("queued")){return Err(AppError::bad("队列排序仅适用于管理员的排队中文件"))}
    let order=match sort{"latest"=>"f.created_at DESC,f.file_id DESC","oldest"=>"f.created_at ASC,f.file_id ASC","size"|"size_desc"=>"f.byte_size DESC,f.created_at DESC,f.file_id DESC","size_asc"=>"f.byte_size ASC,f.created_at DESC,f.file_id DESC","access"|"active"=>"COALESCE(v.requests,0) DESC,COALESCE(v.downloads,0) DESC,f.created_at DESC,f.file_id DESC","downloads"=>"COALESCE(v.downloads,0) DESC,f.created_at DESC,f.file_id DESC","recent_downloads"=>"COALESCE(v.downloads30,0) DESC,f.created_at DESC,f.file_id DESC","queue_next"|"queue_last"=>"",_=>return Err(AppError::bad("文件排序方式无效"))};
    let mut count = QueryBuilder::<MySql>::new("SELECT COUNT(*) FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE ");
    let target_user=if all{q.user_id.filter(|id|*id>0)}else{Some(actor.id())};
    file_filters(&mut count, &q, target_user);
    let total: i64 = count.build_query_scalar().fetch_one(&app.pool).await?;
    let mut queue_ranks=HashMap::new();
    let rows=if queue_sort {
        let mut candidates=QueryBuilder::<MySql>::new("SELECT f.file_id FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE ");
        file_filters(&mut candidates,&q,target_user);
        let visible:std::collections::HashSet<String>=candidates.build_query_scalar().fetch_all(&app.pool).await?.into_iter().collect();
        let global=crate::pan_moderation::queue_order(&app).await?;
        queue_ranks=global.iter().enumerate().map(|(index,id)|(id.clone(),index+1)).collect();
        let mut ordered=global.into_iter().filter(|id|visible.contains(id)).collect::<Vec<_>>();
        if sort=="queue_last"{ordered.reverse();}
        let page_ids=ordered.into_iter().skip((page as usize-1)*size as usize).take(size as usize).collect::<Vec<_>>();
        if page_ids.is_empty(){Vec::new()}else{
            let mut query=QueryBuilder::<MySql>::new(format!("SELECT {FILE_COLUMNS} FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id IN ("));
            {let mut values=query.separated(",");for id in &page_ids{values.push_bind(id);}}
            query.push(")");
            let mut result=query.build_query_as::<FileAccess>().fetch_all(&app.pool).await?;
            let positions:HashMap<_,_>=page_ids.iter().enumerate().map(|(i,id)|(id.as_str(),i)).collect();
            result.sort_by_key(|row|positions.get(row.file_id.as_str()).copied().unwrap_or(usize::MAX));
            result
        }
    }else{
        let mut rows = QueryBuilder::<MySql>::new(format!("SELECT {FILE_COLUMNS} FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id "));
        if ["access","active","downloads","recent_downloads"].contains(&sort){
            if sort=="recent_downloads"{rows.push("LEFT JOIN (SELECT file_id,SUM(full_downloads) AS downloads30 FROM pan_access_daily WHERE day>=DATE_SUB(UTC_DATE(),INTERVAL 29 DAY) GROUP BY file_id) v ON v.file_id=f.file_id ");}
            else{rows.push("LEFT JOIN (SELECT file_id,SUM(requests) AS requests,SUM(full_downloads) AS downloads FROM pan_access_daily WHERE file_id<>''");
                if !all{rows.push(" AND owner_id=").push_bind(actor.id());}
                rows.push(" GROUP BY file_id) v ON v.file_id=f.file_id ");}
        }
        rows.push("WHERE ");
        file_filters(&mut rows, &q, target_user);
        rows.push(" ORDER BY ").push(order).push(" LIMIT ").push_bind(i64::from(size))
            .push(" OFFSET ").push_bind(i64::from(page-1)*i64::from(size));
        rows.build_query_as::<FileAccess>().fetch_all(&app.pool).await?
    };
    let ids=rows.iter().map(|row|row.file_id.clone()).collect::<Vec<_>>();
    let object_ids=rows.iter().map(|row|row.object_id).collect::<Vec<_>>();
    let audience=if all{crate::pan_moderation::SummaryAudience::Reviewer}else{crate::pan_moderation::SummaryAudience::Owner};
    let mut summaries=crate::pan_moderation::security_summaries(&app,&ids,audience).await?;
    let mut protected = std::collections::HashSet::<String>::new();
    if !rows.is_empty() {
        let mut query = QueryBuilder::<MySql>::new("SELECT file_id FROM pan_file_access WHERE password_hash IS NOT NULL AND file_id IN (");
        let mut ids = query.separated(",");
        for row in &rows { ids.push_bind(&row.file_id); }
        ids.push_unseparated(")");
        protected.extend(query.build_query_scalar::<String>().fetch_all(&app.pool).await?);
    }
    let profiles=crate::pan_storage::lifecycle_profiles(&app,&object_ids).await?;
    let user_ids=rows.iter().filter_map(|row|row.user_id).collect::<std::collections::HashSet<_>>();
    let mut owners=HashMap::new();
    if !user_ids.is_empty(){let mut query=QueryBuilder::<MySql>::new("SELECT CAST(user_id AS SIGNED),user_name,nick_name FROM sys_user WHERE user_id IN (");let mut separated=query.separated(",");for uid in &user_ids{separated.push_bind(*uid);}separated.push_unseparated(")");for(uid,user_name,nick_name)in query.build_query_as::<(i64,String,String)>().fetch_all(&app.pool).await?{owners.insert(uid,(user_name,nick_name));}}
    let rows=rows.into_iter().map(|row|{let id=row.file_id.clone();let object_id=row.object_id;let owner=row.user_id.and_then(|uid|owners.get(&uid));let mut value=serde_json::to_value(row).unwrap_or(Value::Null);value["passwordRequired"]=json!(protected.contains(&id));value["uploaderUserName"]=owner.map(|v|json!(&v.0)).unwrap_or(Value::Null);value["uploaderName"]=owner.map(|v|json!(if v.1.trim().is_empty(){&v.0}else{&v.1})).unwrap_or(Value::Null);value["securitySummary"]=summaries.remove(&id).unwrap_or(Value::Null);value["storageProfile"]=profiles.get(&object_id).cloned().unwrap_or(Value::Null);if let Some(rank)=queue_ranks.get(&id){value["queueRank"]=json!(rank);}value}).collect::<Vec<_>>();
    Ok(Json(data(json!({"rows":rows,"total":total,"pageNum":page,"pageSize":size}))))
}
fn file_filters(builder: &mut QueryBuilder<'_, MySql>, q: &FileQuery, user: Option<i64>) {
    builder.push(if q.status.as_deref()==Some("trash") {"f.deleted_at IS NOT NULL"} else {"f.deleted_at IS NULL"});
    if let Some(user) = user { builder.push(" AND f.user_id=").push_bind(user); }
    if let Some(status) = &q.status {
        if let Some(filter)=crate::pan_moderation::queue_filter(status){builder.push(filter);}
        else if ["pending","processing","normal","approved","blocked","manual_review"].contains(&status.as_str()) {
            builder.push(" AND f.security_status=").push_bind(status.clone());
        } else if ["public","private","hidden","paused"].contains(&status.as_str()) {
            builder.push(" AND f.visibility=").push_bind(status.clone());
        }
    }
    if let Some(keyword) = &q.keyword {
        let keyword: String = keyword.trim().chars().take(180).collect();
        if !keyword.is_empty() {
            let pattern=format!("%{keyword}%");
            // Identifier and digest columns use an ASCII collation. Casting them
            // prevents a non-ASCII filename search from failing the whole list.
            builder.push(" AND (f.name LIKE ").push_bind(pattern.clone())
                .push(" OR CAST(f.file_id AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern.clone())
                .push(" OR CAST(o.md5 AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern.clone())
                .push(" OR CAST(COALESCE(o.sha256,'') AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern.clone())
                .push(" OR EXISTS(SELECT 1 FROM pan_file_alias a WHERE a.file_id=f.file_id AND CAST(a.alias AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern)
                .push("))");
        }
    }
    if let Some(ext) = &q.extension { if !ext.is_empty() { builder.push(" AND f.extension=").push_bind(ext.to_ascii_lowercase()); } }
}
#[derive(Deserialize)]
struct RenameInput { name: String }
async fn rename_file(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap, Json(input): Json<RenameInput>) -> Result<Json<Value>> {
    let actor = bound_actor(&app,&headers).await?;
    let row = access_file(&app,&actor,&id,FilePurpose::Metadata).await?;
    actor.require(if row.user_id==Some(actor.id()) {"pan:file:edit"} else {"pan:manage:file:edit"})?;
    let (name, ext) = clean_name(&input.name)?;
    if ext != row.extension { return Err(AppError::bad("重命名不能改变文件类型")); }
    let mut tx = app.pool.begin().await?;
    let changed=sqlx::query("UPDATE pan_files SET name=?,updated_at=NOW() WHERE file_id=? AND deleted_at IS NULL")
        .bind(name).bind(&id).execute(&mut *tx).await?.rows_affected();
    if changed==0 { return Err(AppError::missing()); }
    event(&mut tx,Some(actor.id()),&row.principal,Some(&id),None,"file.rename","").await?;
    tx.commit().await?;
    Ok(Json(data(json!({"fileId":id}))))
}
async fn download_file(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap, method: Method) -> Result<Response> {
    let actor = bound_actor(&app,&headers).await?;
    let row = access_file(&app,&actor,&id,FilePurpose::Download).await?;
    crate::pan_storage::serve_content(&app,&row, &headers, method==Method::HEAD, false).await
}
async fn preview_file(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap, method: Method) -> Result<Response> {
    let actor = bound_actor(&app, &headers).await?;
    let row = access_file(&app, &actor, &id, FilePurpose::Preview).await?;
    crate::pan_storage::serve_content(&app,&row, &headers, method == Method::HEAD, true).await
}
pub async fn serve_local_content(row: &FileAccess, headers: &HeaderMap, head: bool, inline: bool) -> Result<Response> {
    ensure_content_allowed(row)?;
    if row.deleted_at.is_some() { return Err(AppError(StatusCode::GONE,"文件已删除".into())); }
    let path = local_object_path(row)?;
    let meta = fs::symlink_metadata(&path).await.map_err(io_error)?;
    if !meta.is_file() || meta.len()!=row.byte_size as u64 { return Err(conflict("文件实体大小与记录不一致")); }
    let file = fs::File::open(path).await.map_err(io_error)?;
    serve_opened_content(row,file,headers,head,inline).await
}
pub(crate) fn content_etag(row:&FileAccess)->String {
    match &row.sha256 {Some(sha)=>format!("\"{sha}\""),None=>format!("W/\"md5-{}-{}\"",row.md5,row.byte_size)}
}
pub(crate) async fn serve_opened_content(row:&FileAccess,mut file:fs::File,headers:&HeaderMap,head:bool,inline:bool)->Result<Response>{
    ensure_content_allowed(row)?;
    if row.deleted_at.is_some(){return Err(AppError(StatusCode::GONE,"文件已删除".into()));}
    let meta=file.metadata().await.map_err(io_error)?;
    if !meta.is_file()||meta.len()!=row.byte_size as u64{return Err(conflict("文件实体大小与记录不一致"));}
    let etag = content_etag(row);
    let range_header = headers.get(header::RANGE).and_then(|h|h.to_str().ok());
    let use_range = headers.get(header::IF_RANGE).map(|h|!etag.starts_with("W/")&&h.to_str().ok()==Some(etag.as_str())).unwrap_or(true);
    let range = match parse_range(if use_range {range_header} else {None}, row.byte_size as u64) {
        Ok(range) => range,
        Err(_) => {
            let mut res = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            res.headers_mut().insert(header::CONTENT_RANGE, HeaderValue::from_str(&format!("bytes */{}",row.byte_size)).unwrap());
            return Ok(res);
        }
    };
    let (start,len,partial) = range;
    if start>0 { file.seek(std::io::SeekFrom::Start(start)).await.map_err(io_error)?; }
    let body = if head {Body::empty()} else {Body::from_stream(ReaderStream::with_capacity(file.take(len),BUFFER_BYTES))};
    let mut res = Response::new(body);
    *res.status_mut() = if partial {StatusCode::PARTIAL_CONTENT} else {StatusCode::OK};
    let h = res.headers_mut();
    h.insert(header::CONTENT_LENGTH,HeaderValue::from_str(&len.to_string()).unwrap());
    h.insert(header::ACCEPT_RANGES,HeaderValue::from_static("bytes"));
    h.insert(header::ETAG,HeaderValue::from_str(&etag).unwrap());
    h.insert(header::CACHE_CONTROL,HeaderValue::from_static("private, no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS,HeaderValue::from_static("nosniff"));
    h.insert("x-robots-tag",HeaderValue::from_static("noindex, nofollow, noarchive"));
    h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static(content_csp(inline,&row.extension)));
    h.insert(header::CONTENT_TYPE,HeaderValue::from_static(if inline {safe_media_type(&row.extension)} else {"application/octet-stream"}));
    let filename=percent_encoding::utf8_percent_encode(&row.name,percent_encoding::NON_ALPHANUMERIC).to_string();
    h.insert(header::CONTENT_DISPOSITION,HeaderValue::from_str(&format!("{}; filename=\"download\"; filename*=UTF-8''{}",if inline {"inline"} else {"attachment"},filename)).unwrap());
    if partial {h.insert(header::CONTENT_RANGE,HeaderValue::from_str(&format!("bytes {}-{}/{}",start,start+len-1,row.byte_size)).unwrap());}
    Ok(res)
}
pub(crate) fn safe_media_type(ext: &str) -> &'static str {
    match ext {"jpg"|"jpeg"=>"image/jpeg","png"=>"image/png","gif"=>"image/gif","webp"=>"image/webp","bmp"=>"image/bmp","avif"=>"image/avif","svg"=>"image/svg+xml",
        "mp4"=>"video/mp4","webm"=>"video/webm","mov"=>"video/quicktime","m4v"=>"video/x-m4v","ogg"|"ogv"=>"video/ogg",
        "mp3"=>"audio/mpeg","wav"=>"audio/wav","m4a"=>"audio/mp4","flac"=>"audio/flac","aac"=>"audio/aac","oga"|"opus"=>"audio/ogg",
        "doc"=>"application/msword","docx"=>"application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls"=>"application/vnd.ms-excel","xlsx"=>"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt"=>"application/vnd.ms-powerpoint","pptx"=>"application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pdf"=>"application/pdf","txt"|"md"|"csv"|"json"|"log"|"yaml"|"yml"|"xml"=>"text/plain; charset=utf-8",_=>"application/octet-stream"}
}
pub(crate) fn content_csp(inline:bool,ext:&str)->&'static str{
    let media_type=safe_media_type(ext);
    if inline&&ext=="svg"{
        "sandbox; default-src 'none'; style-src 'unsafe-inline'; form-action 'none'"
    }else if inline&&(media_type.starts_with("video/")||media_type.starts_with("audio/")){
        "sandbox; default-src 'none'; media-src *"
    }else{"sandbox; default-src 'none'"}
}
fn parse_range(header: Option<&str>, size: u64) -> std::result::Result<(u64,u64,bool),()> {
    let Some(header)=header else {return Ok((0,size,false))};
    let range=header.strip_prefix("bytes=").ok_or(())?;
    if range.contains(',') || size==0 {return Err(())}
    let (start,end)=range.split_once('-').ok_or(())?;
    if start.is_empty() {
        let suffix=end.parse::<u64>().map_err(|_|())?;
        if suffix==0 {return Err(())}
        let length=suffix.min(size); return Ok((size-length,length,true));
    }
    let start=start.parse::<u64>().map_err(|_|())?;
    if start>=size {return Err(())}
    let end=if end.is_empty(){size-1}else{end.parse::<u64>().map_err(|_|())?.min(size-1)};
    if end<start {return Err(())}
    Ok((start,end-start+1,true))
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct BatchInput { action: String, #[serde(default)] file_ids: Vec<String> }
async fn batch_files(State(app): State<App>, headers: HeaderMap, Json(mut input): Json<BatchInput>) -> Result<Json<Value>> {
    let actor=bound_actor(&app,&headers).await?;
    if input.action=="emptyTrash" {
        actor.require("pan:file:delete")?;
        input.file_ids=sqlx::query_scalar("SELECT file_id FROM pan_files WHERE user_id=? AND deleted_at IS NOT NULL ORDER BY file_id LIMIT 200")
            .bind(actor.id()).fetch_all(&app.pool).await?;
        input.action="purge".into();
    }
    if !["trash","restore","purge"].contains(&input.action.as_str()) {return Err(AppError::bad("不支持的批量操作"));}
    input.file_ids.sort(); input.file_ids.dedup();
    if input.file_ids.len()>200 {return Err(AppError::bad("一次最多操作 200 个文件"));}
    let mut success=Vec::new(); let mut failed=Vec::new();
    for id in input.file_ids {
        match mutate_file(&app,&actor,&id,&input.action).await {
            Ok(())=>success.push(id), Err(e)=>failed.push(json!({"fileId":id,"message":e.1})),
        }
    }
    Ok(Json(data(json!({"action":input.action,"succeeded":success,"failed":failed,"batchLimit":200}))))
}
pub(crate) async fn mutate_file(app:&App,actor:&auth::Actor,id:&str,action:&str)->Result<()> {
    let row=access_file(app,actor,id,FilePurpose::Metadata).await?;
    actor.require(if row.user_id==Some(actor.id()) {"pan:file:delete"} else {"pan:manage:file:delete"})?;
    mutate_file_record(app,&row,Some(actor.id()),action).await
}
async fn mutate_file_record(app:&App,row:&FileAccess,actor:Option<i64>,action:&str)->Result<()> {
    // A remote HEAD must not occupy user/file locks while waiting on the network.
    if action=="restore"&&row.deleted_at.is_some(){crate::pan_storage::verify_object(app,row).await?;}
    let mut tx=app.pool.begin().await?;
    let (q,_)=group_quota_in_tx(&mut tx,&row.principal,true).await?;
    if actor==row.user_id && q.allow_delete!=1 {return Err(AppError::forbidden());}
    // The worker locks a job before its file. Keep the same order when moving
    // a file in or out of the recycle bin.
    let _:Option<i64>=sqlx::query_scalar("SELECT job_id FROM pan_moderation_jobs WHERE file_id=? FOR UPDATE")
        .bind(&row.file_id).fetch_optional(&mut *tx).await?;
    let current:Option<(Option<NaiveDateTime>,String,i64)>=sqlx::query_as("SELECT deleted_at,security_status,object_id FROM pan_files WHERE file_id=? FOR UPDATE")
        .bind(&row.file_id).fetch_optional(&mut *tx).await?;
    let (deleted,status,current_object_id)=current.ok_or_else(AppError::missing)?;
    match action {
        "trash" if deleted.is_none()=>{
            sqlx::query("UPDATE pan_files SET deleted_at=NOW(),deletion_reason='user',updated_at=NOW() WHERE file_id=?").bind(&row.file_id).execute(&mut *tx).await?;
            sqlx::query("UPDATE pan_moderation_jobs SET status='missing',lease_token=NULL,lease_until=NULL,phase='',last_error='文件已删除',started_at=NULL WHERE file_id=? AND status IN('queued','retry_wait','processing','repair_wait')")
                .bind(&row.file_id).execute(&mut *tx).await?;
            sqlx::query("UPDATE pan_user_storage SET used_bytes=GREATEST(0,used_bytes-?) WHERE principal=?").bind(row.byte_size).bind(&row.principal).execute(&mut *tx).await?;
        }
        "restore" if deleted.is_some()=>{
            if current_object_id!=row.object_id{return Err(conflict("文件存储刚发生变更，请重试恢复"));}
            if q.max_storage_bytes>0 && q.used_bytes.saturating_add(q.reserved_bytes).saturating_add(row.byte_size)>q.max_storage_bytes {return Err(AppError::bad("可用空间不足，无法恢复"));}
            sqlx::query("UPDATE pan_files SET deleted_at=NULL,deletion_reason=NULL,updated_at=NOW() WHERE file_id=?").bind(&row.file_id).execute(&mut *tx).await?;
            let interrupted:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pan_moderation_jobs WHERE file_id=? AND status='missing')").bind(&row.file_id).fetch_one(&mut *tx).await?;
            let resumed=crate::pan_moderation::resume_file_access(&mut tx,&row.file_id).await?;
            if interrupted || resumed || matches!(status.as_str(),"pending"|"processing"){
                sqlx::query("INSERT INTO pan_moderation_jobs(file_id,status,attempts,next_attempt_at,last_error) VALUES(?,'queued',0,NOW(),'') ON DUPLICATE KEY UPDATE status='queued',attempts=0,stalled_attempts=0,progress_count=0,next_attempt_at=NOW(),lease_token=NULL,lease_until=NULL,phase='',last_error='',started_at=NULL,completed_at=NULL")
                    .bind(&row.file_id).execute(&mut *tx).await?;
            }
            sqlx::query("UPDATE pan_user_storage SET used_bytes=used_bytes+? WHERE principal=?").bind(row.byte_size).bind(&row.principal).execute(&mut *tx).await?;
        }
        "purge"=>{
            if deleted.is_none(){return Err(AppError::bad("请先将文件移入回收站"));}
            sqlx::query("SELECT object_id FROM pan_objects WHERE object_id=? FOR UPDATE").bind(current_object_id).fetch_one(&mut *tx).await?;
            sqlx::query("DELETE FROM pan_files WHERE file_id=?").bind(&row.file_id).execute(&mut *tx).await?;
            sqlx::query("UPDATE pan_objects SET ref_count=GREATEST(0,ref_count-1),updated_at=NOW() WHERE object_id=?").bind(current_object_id).execute(&mut *tx).await?;
        }
        _=>(), // repeat trash/restore is idempotent
    }
    event(&mut tx,actor,&row.principal,Some(&row.file_id),None,&format!("file.{action}"),"").await?;
    tx.commit().await?;
    Ok(())
}
async fn delete_anonymous_file(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap)->Result<Json<Value>> {
    valid_id(&id)?;
    let hash=upload_token(&headers).ok_or_else(AppError::missing)?;
    let row=sqlx::query_as::<_,FileAccess>(&format!("SELECT {FILE_COLUMNS} FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=? AND f.user_id IS NULL AND f.delete_token_hash=?"))
        .bind(&id).bind(hash).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)?;
    mutate_file_record(&app,&row,None,"trash").await?;
    Ok(Json(data(json!({"fileId":id,"status":"trash"}))))
}
async fn event(tx:&mut Transaction<'_,MySql>,actor:Option<i64>,principal:&str,file:Option<&str>,upload:Option<&str>,action:&str,detail:&str)->Result<()> {
    sqlx::query("INSERT INTO pan_file_events(actor_user_id,principal,file_id,upload_id,action,detail) VALUES(?,?,?,?,?,?)")
        .bind(actor).bind(principal).bind(file).bind(upload).bind(action).bind(detail).execute(&mut **tx).await?;
    Ok(())
}

pub fn start_cleanup(app:App) {
    crate::drain::spawn(async move {
        let mut interval=tokio::time::interval(Duration::from_secs(300));
        while crate::drain::tick(&mut interval).await {
            if let Err(error)=cleanup_once(&app).await {tracing::warn!(message=%error.1,"pan cleanup deferred");}
        }
    });
}
pub async fn cleanup_once(app:&App)->Result<Value> {
    let sessions=sqlx::query_as::<_,Session>("SELECT * FROM pan_upload_sessions WHERE (status='open' AND expires_at<NOW()) OR (status<>'open' AND (staging_reserved_bytes>0 OR cleaned_at IS NULL) AND (lease_token IS NULL OR lease_until IS NULL OR lease_until<NOW())) ORDER BY updated_at LIMIT 100")
        .fetch_all(&app.pool).await?;
    let mut expired=0;
    for s in sessions {
        if s.status=="open" {match close_session(app,&s,"expired").await{Ok(())=>expired+=1,Err(error)=>{tracing::warn!(message=%error.1,"expired upload cleanup deferred");continue;}}}
        if let Err(error)=cleanup_closed_session(app,&s.upload_id).await{tracing::warn!(message=%error.1,"pan session cleanup deferred");}
    }
    let idle=sqlx::query_as::<_,Session>("SELECT * FROM pan_upload_sessions WHERE status='open' AND expires_at>NOW() AND updated_at<DATE_SUB(NOW(),INTERVAL 15 MINUTE) AND (lease_token IS NULL OR lease_until<NOW()) ORDER BY updated_at LIMIT 50")
        .fetch_all(&app.pool).await?;
    let mut orphan_parts=0;
    for s in idle {
        let Ok(mut lease)=lease_session(app,&s).await else {continue};
        let referenced:HashSet<String>=sqlx::query_scalar::<_,String>("SELECT part_path FROM pan_upload_parts WHERE upload_id=?")
            .bind(&s.upload_id).fetch_all(&app.pool).await?.into_iter().collect();
        if let Ok(mut entries)=fs::read_dir(data_root().join("sessions").join(&s.upload_id)).await {
            let mut inspected=0;
            while let Some(entry)=entries.next_entry().await.map_err(io_error)? {
                inspected+=1;if inspected>1000 {break;}
                let relative=format!("sessions/{}/{}",s.upload_id,entry.file_name().to_string_lossy());
                if referenced.contains(&relative) {continue;}
                let Ok(metadata)=entry.metadata().await else {continue};
                let old=metadata.modified().ok().and_then(|t|t.elapsed().ok()).is_some_and(|age|age>Duration::from_secs(900));
                if metadata.is_file() && old && fs::remove_file(entry.path()).await.is_ok(){orphan_parts+=1;}
            }
        }
        lease.release().await?;
    }
    // Storage GC also protects remote objects, active preparation leases and legacy read-only data.
    let removed=match crate::pan_storage::gc_once(app).await{Ok(count)=>count,Err(error)=>{tracing::warn!(message=%error.1,"object cleanup deferred; retention continues");0}};
    let retained_sessions=sqlx::query("DELETE FROM pan_upload_sessions WHERE status<>'open' AND cleaned_at IS NOT NULL AND staging_reserved_bytes=0 AND lease_token IS NULL AND updated_at<DATE_SUB(NOW(),INTERVAL 30 DAY) ORDER BY updated_at LIMIT 500")
        .execute(&app.pool).await?.rows_affected();
    let retained_events=sqlx::query("DELETE FROM pan_file_events WHERE created_at<DATE_SUB(NOW(),INTERVAL 30 DAY) ORDER BY created_at,event_id LIMIT 2000")
        .execute(&app.pool).await?.rows_affected();
    let guests:Vec<String>=sqlx::query_scalar("SELECT s.principal FROM pan_user_storage s WHERE s.user_id IS NULL AND s.used_bytes=0 AND s.reserved_bytes=0 AND s.updated_at<DATE_SUB(NOW(),INTERVAL 30 DAY) AND NOT EXISTS(SELECT 1 FROM pan_files f WHERE f.principal=s.principal) AND NOT EXISTS(SELECT 1 FROM pan_upload_sessions u WHERE u.principal=s.principal) ORDER BY s.updated_at LIMIT 500")
        .fetch_all(&app.pool).await?;
    let mut retained_guests=0;
    for principal in guests{
        retained_guests+=sqlx::query("DELETE FROM pan_user_storage WHERE principal=? AND user_id IS NULL AND used_bytes=0 AND reserved_bytes=0 AND NOT EXISTS(SELECT 1 FROM pan_files WHERE principal=?) AND NOT EXISTS(SELECT 1 FROM pan_upload_sessions WHERE principal=?)")
            .bind(&principal).bind(&principal).bind(&principal).execute(&app.pool).await?.rows_affected();
    }
    Ok(json!({"expiredSessions":expired,"removedObjects":removed,"removedOrphanParts":orphan_parts,"prunedSessions":retained_sessions,"prunedEvents":retained_events,"prunedAnonymousAccounts":retained_guests}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_staging_is_a_local_content_pool() {
        assert!(is_local_content_pool("review_897a1e08d215a1f02df8"));
        assert!(is_local_content_pool("free_local"));
        assert!(!is_local_content_pool("quark_free"));
        assert!(!is_local_content_pool("review_../../secret"));
        assert!(!is_local_content_pool("review_"));
    }
    #[test]
    fn ranges_cover_suffix_open_and_rejection() {
        assert_eq!(parse_range(None,100),Ok((0,100,false)));
        assert_eq!(parse_range(Some("bytes=10-19"),100),Ok((10,10,true)));
        assert_eq!(parse_range(Some("bytes=90-"),100),Ok((90,10,true)));
        assert_eq!(parse_range(Some("bytes=-12"),100),Ok((88,12,true)));
        assert_eq!(parse_range(Some("bytes=0-999"),100),Ok((0,100,true)));
        assert!(parse_range(Some("bytes=100-"),100).is_err());
        assert!(parse_range(Some("bytes=0-1,3-4"),100).is_err());
        assert!(parse_range(Some("bytes=-0"),100).is_err());
    }
    #[test]
    fn logical_id_and_relative_paths_reject_escape() {
        assert!(valid_id("../etc/passwd").is_err());
        assert!(valid_id("0123456789abcdef0123456789abcdef").is_ok());
        assert!(content_path("../secret").is_err());
        assert!(content_path("/etc/passwd").is_err());
    }
    #[test]
    fn risky_names_and_digest_input_are_rejected() {
        assert!(clean_name("report\u{202e}gpj.exe").is_err());
        assert!(normalize_digest(Some("broken".into()),64).is_err());
        assert_eq!(normalize_digest(Some("A".repeat(64)),64).unwrap(),Some("a".repeat(64)));
    }
    #[test]
    fn configured_extension_policy_controls_executables() {
        assert!(check_extension("exe", "cheat,apk", "blacklist").is_ok());
        assert!(check_extension("apk", "cheat,.APK", "blacklist").is_err());
        assert!(check_extension("exe", "", "whitelist").is_err());
        assert!(check_extension("?", "?", "blacklist").is_err());
    }
    #[test]
    fn preview_mime_types_cover_the_documented_native_matrix() {
        assert_eq!(safe_media_type("bmp"),"image/bmp");
        assert_eq!(safe_media_type("mov"),"video/quicktime");
        assert_eq!(safe_media_type("ogv"),"video/ogg");
        assert_eq!(safe_media_type("m4a"),"audio/mp4");
        assert_eq!(safe_media_type("flac"),"audio/flac");
        assert_eq!(safe_media_type("opus"),"audio/ogg");
        assert_eq!(safe_media_type("pdf"),"application/pdf");
        assert_eq!(safe_media_type("pptx"),"application/vnd.openxmlformats-officedocument.presentationml.presentation");
        assert_eq!(safe_media_type("svg"),"image/svg+xml");
    }
    #[test]
    fn direct_media_preview_allows_browser_player_without_relaxing_downloads() {
        assert_eq!(content_csp(true,"mp4"),"sandbox; default-src 'none'; media-src *");
        assert_eq!(content_csp(true,"m4a"),"sandbox; default-src 'none'; media-src *");
        assert_eq!(content_csp(false,"mp4"),"sandbox; default-src 'none'");
        assert_eq!(content_csp(true,"pdf"),"sandbox; default-src 'none'");
        assert_eq!(content_csp(true,"svg"),"sandbox; default-src 'none'; style-src 'unsafe-inline'; form-action 'none'");
        assert_eq!(content_csp(false,"svg"),"sandbox; default-src 'none'");
    }
    #[test]
    fn upload_part_concurrency_scales_but_stays_bounded() {
        assert_eq!(part_concurrency(1),1);
        assert_eq!(part_concurrency(2),2);
        assert_eq!(part_concurrency(7),2);
        assert_eq!(part_concurrency(8),4);
        assert_eq!(part_concurrency(10_000),4);
    }
    #[test]
    fn s3_pool_allows_unlimited_single_file_and_scales_part_size() {
        let mut q = GroupQuota {
            group_id: 100004, name: "会员".into(), enabled: 1, allow_upload: 1, allow_delete: 1, allow_preview: 1,
            max_file_bytes: 0, max_storage_bytes: 64424509440, max_active_uploads: 8, used_bytes: 0, reserved_bytes: 0,
            paid: true, overage_cents_per_gib: 0, shared_space: false, personal_used_bytes: 0,
            storage_pool: "private_eu".into(), storage_driver: "s3".into(),
        };
        assert_eq!(effective_file_limit(&q), 0);
        assert!(is_s3_unlimited(&q));
        assert!(file_size_allowed(&q, 50 * 1024 * 1024 * 1024));
        assert!(file_size_allowed(&q, 200 * 1024 * 1024 * 1024));
        assert_eq!(s3_chunk_bytes(10 * 1024 * 1024 * 1024), CHUNK_BYTES);
        assert_eq!(s3_chunk_bytes(64 * 1024 * 1024 * 1024), CHUNK_BYTES);
        let chunk_100g = s3_chunk_bytes(100 * 1024 * 1024 * 1024);
        assert!(chunk_100g >= 16 * 1024 * 1024 && chunk_100g % CHUNK_BYTES == 0);
        assert!((100_i64 * 1024 * 1024 * 1024 + chunk_100g - 1) / chunk_100g <= 10_000);
        q.storage_driver = "quark".into();
        assert!(!is_s3_unlimited(&q));
        assert_eq!(effective_file_limit(&q), max_file_bytes());
        assert!(!file_size_allowed(&q, max_file_bytes() + 1));
    }
}

async fn bound_actor(app: &App, headers: &HeaderMap) -> Result<auth::Actor> {
    let actor = crate::pan_api::file_actor(app, headers).await?;
    crate::pan_accounts::require_bound_email(app, &actor).await?;
    Ok(actor)
}

async fn upload_bound_actor(app:&App,headers:&HeaderMap,part_id:Option<&str>)->Result<auth::Actor>{
    match crate::pan_transfer::upload_actor(app,headers,part_id).await? {
        Some(actor)=>Ok(actor),
        None=>bound_actor(app,headers).await,
    }
}

async fn revoke_upload_file(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap)->Result<Json<Value>>{
    let actor=upload_bound_actor(&app,&headers,None).await?;
    actor.require("pan:file:delete")?;
    let session=get_session(&app,&headers,&id,false).await?;
    if session.user_id!=Some(actor.id()) { return Err(AppError::missing()); }
    let file_id=session.completed_file_id.ok_or_else(AppError::missing)?;
    let file=sqlx::query_as::<_,FileAccess>(&format!("SELECT {FILE_COLUMNS} FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=? AND f.user_id=? AND f.source_upload_id=?"))
        .bind(&file_id).bind(actor.id()).bind(&id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)?;
    mutate_file_record(&app,&file,Some(actor.id()),"trash").await?;
    Ok(Json(data(json!({"fileId":file_id}))))
}

/// Internal ingestion for durable offline/API jobs. It never fabricates a login token.
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct OwnedUpload {
    pub upload_id:String,pub size:i64,pub chunk_bytes:i64,pub part_count:i32,
    pub received_bytes:i64,pub status:String,pub file_id:Option<String>,pub parts:Vec<OwnedPart>,
}
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct OwnedPart{pub part_index:i32,pub byte_size:i64,pub sha256:String}
async fn current_upload_actor(app:&App,caller:&auth::Actor)->Result<auth::Actor>{
    caller.require("pan:file:upload")?;
    let mut current=auth::actor_for_user(app,caller.id()).await?;
    if caller.api_credential{current.api_credential=true;current.permissions.retain(|permission|caller.permissions.contains(permission));}
    current.require("pan:file:upload")?;
    crate::pan_accounts::require_bound_email(app,&current).await?;Ok(current)
}
async fn owned_session_record(app:&App,actor:&auth::Actor,id:&str)->Result<Session>{
    valid_id(id)?;
    sqlx::query_as::<_,Session>("SELECT * FROM pan_upload_sessions WHERE upload_id=? AND user_id=?")
        .bind(id).bind(actor.id()).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)
}
async fn owned_upload_view(app:&App,s:Session)->Result<OwnedUpload>{
    let parts=sqlx::query_as::<_,Part>("SELECT part_index,byte_size,sha256,part_path,remote_etag FROM pan_upload_parts WHERE upload_id=? ORDER BY part_index")
        .bind(&s.upload_id).fetch_all(&app.pool).await?;
    Ok(OwnedUpload{upload_id:s.upload_id,size:s.expected_bytes,chunk_bytes:s.chunk_bytes,part_count:s.part_count,
        received_bytes:s.received_bytes,status:s.status,file_id:s.completed_file_id,
        parts:parts.into_iter().map(|part|OwnedPart{part_index:part.part_index,byte_size:part.byte_size,sha256:part.sha256}).collect()})
}
pub(crate) async fn begin_owned_budget(app:&App,actor:&auth::Actor,name:&str,size:i64,max_overage_cents:i64)->Result<OwnedUpload>{
    let current=current_upload_actor(app,actor).await?;
    let (session,_)=new_session_for_identity(app,UploadInput{name:name.into(),size,sha256:None,md5:None,max_overage_cents:Some(max_overage_cents),visibility:None,extraction_code:None},false,auth::random_hex(16),user_identity(&current),None,None).await?;
    owned_upload_view(app,session).await
}
pub(crate) async fn query_owned(app:&App,actor:&auth::Actor,id:&str)->Result<OwnedUpload>{
    let current=current_upload_actor(app,actor).await?;
    owned_upload_view(app,owned_session_record(app,&current,id).await?).await
}
pub(crate) async fn part_owned(app:&App,actor:&auth::Actor,id:&str,index:i32,body:Body)->Result<()>{
    let current=current_upload_actor(app,actor).await?;let session=owned_session_record(app,&current,id).await?;
    write_part(app,&session,index,body).await?;Ok(())
}
pub(crate) async fn shrink_owned(app:&App,actor:&auth::Actor,id:&str,actual:i64)->Result<OwnedUpload>{
    let current=current_upload_actor(app,actor).await?;let mut session=owned_session_record(app,&current,id).await?;
    let mut lease=lease_session(app,&session).await?;
    compat_upload::shrink_session(app,&mut session,actual).await?;lease.release().await?;
    owned_upload_view(app,session).await
}
pub(crate) async fn finish_owned(app:&App,actor:&auth::Actor,id:&str)->Result<Value>{
    let current=current_upload_actor(app,actor).await?;let session=owned_session_record(app,&current,id).await?;
    finish_upload(app,&session).await
}
pub(crate) async fn cancel_owned(app:&App,actor:&auth::Actor,id:&str)->Result<()>{
    // Existing worker authority may always release its own resources after revocation.
    // HTTP callers still authenticate before reaching this method; no file bytes are exposed.
    let session=owned_session_record(app,actor,id).await?;close_session(app,&session,"canceled").await
}

/// Narrow cleanup authority for persisted offline tasks, including disabled/deleted owners.
pub(crate) async fn cancel_task_upload(app:&App,user_id:i64,id:&str)->Result<()>{
    valid_id(id)?;
    let session=sqlx::query_as::<_,Session>("SELECT * FROM pan_upload_sessions WHERE upload_id=? AND user_id=?")
        .bind(id).bind(user_id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)?;
    close_session(app,&session,"canceled").await
}
