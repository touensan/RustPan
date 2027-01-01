//! Submodule of pan_shares: stored ZIP, durable quota, revocable credentials, private streaming.
use super::*;
use sha2::{Digest,Sha256};
use std::{path::PathBuf,sync::{Arc,OnceLock,atomic::{AtomicBool,Ordering}},time::{Duration,Instant},io::{Read,Write}};
use tokio::{fs,io::{AsyncReadExt,AsyncSeekExt}};
use axum::body::{Body,Bytes};
const GIB:i64=1024*1024*1024;
// Stored entries add central directory/header/name overhead. Reserve this before any output.
const RESERVATION:i64=GIB+1024*1024;
const JOB_SECONDS:u64=20*60;
static PREFLIGHT:OnceLock<Arc<tokio::sync::Semaphore>>=OnceLock::new();
#[derive(Clone,FromRow)]
struct Job{job_id:String,user_id:Option<i64>,share_id:Option<i64>,share_version:Option<i64>,status:String,source_bytes:i64,file_count:i32,zip_bytes:i64,zip_sha256:Option<String>,progress:i32,error:String,token_hash:Option<String>,session_hash:Option<String>,key_hash:Option<String>,auth_cipher:String,lease_token:Option<String>,expires_at:NaiveDateTime}
#[derive(Clone,FromRow)]
struct Item{file_id:String,position:i32,name:String,byte_size:i64,sha256:Option<String>,md5:Option<String>}
#[derive(Deserialize)]#[serde(rename_all="camelCase")]
pub(super) struct ZipInput{#[serde(default)]pub(super) file_ids:Vec<String>}
pub(super) fn router()->Router<App>{Router::new().route("/pan/zip",post(create_owned)).route("/pan/zip/{id}",get(status).delete(cancel)).route("/pan/zip/{id}/download",get(download))}
fn root()->PathBuf{pan_files::data_root().join("zip")}
fn output(id:&str)->PathBuf{root().join(format!("{id}.zip"))}
fn temporary(id:&str)->PathBuf{root().join(format!("{id}.writing"))}
fn limit()->i64{std::env::var("RUSTPAN_ZIP_MAX_BYTES").ok().and_then(|v|v.parse().ok()).filter(|v|*v>=RESERVATION&&*v<=100*GIB).unwrap_or(5*GIB)}
fn retention()->i64{std::env::var("RUSTPAN_ZIP_RETENTION_HOURS").ok().and_then(|v|v.parse::<i64>().ok()).filter(|v|(1..=168).contains(v)).unwrap_or(24)*3600}
fn raw_bearer(h:&HeaderMap)->String{h.get(header::AUTHORIZATION).and_then(|v|v.to_str().ok()).and_then(|v|v.strip_prefix("Bearer ")).unwrap_or("").to_owned()}
fn io_error(e:std::io::Error)->AppError{tracing::warn!(error=%e,"private zip I/O failed");AppError(StatusCode::SERVICE_UNAVAILABLE,"打包存储暂不可用".into())}
fn stopped()->AppError{AppError(StatusCode::CONFLICT,"打包已取消、过期或授权失效".into())}
async fn job(app:&App,id:&str)->Result<Job>{valid_id(id)?;sqlx::query_as("SELECT * FROM pan_zip_jobs WHERE job_id=?").bind(id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)}
async fn manifest(app:&App,id:&str)->Result<Vec<Item>>{Ok(sqlx::query_as("SELECT file_id,position,name,byte_size,sha256,md5 FROM pan_zip_items WHERE job_id=? ORDER BY position").bind(id).fetch_all(&app.pool).await?)}
fn view(j:&Job)->Value{json!({"jobId":j.job_id,"status":j.status,"progress":j.progress,"fileCount":j.file_count,"totalBytes":j.source_bytes,"zipBytes":j.zip_bytes,"error":j.error,"expiresAt":j.expires_at,"pollUrl":format!("/api/pan/zip/{}",j.job_id),"downloadUrl":format!("/api/pan/zip/{}/download",j.job_id)})}
async fn original_actor(app:&App,j:&Job)->Result<Option<auth::Actor>>{
 let a=if let Some(key)=&j.key_hash{Some(crate::pan_api::actor_from_key_hash(app,key).await?)}else if let Some(session)=&j.session_hash{Some(auth::actor_from_session_hash(app,session).await?)}else{None};
 if let Some(a)=&a{if Some(a.id())!=j.user_id{return Err(AppError::forbidden());}pan_accounts::require_bound_email(app,a).await?;}else if j.user_id.is_some(){return Err(AppError::forbidden());}Ok(a)
}
async fn auth_headers(app:&App,j:&Job)->Result<HeaderMap>{let v=pan_accounts::unseal(app,"zip-authorization",&j.auth_cipher)?;let mut h=HeaderMap::new();if let Some(cookie)=v["cookie"].as_str().filter(|v|!v.is_empty()){h.insert(header::COOKIE,HeaderValue::from_str(cookie).map_err(|_|AppError::forbidden())?);}Ok(h)}
fn selected_cookies(h:&HeaderMap)->Result<String>{let value=h.get(header::COOKIE).and_then(|v|v.to_str().ok()).unwrap_or("");if value.len()>24*1024{return Err(AppError::bad("授权Cookie过多，请关闭旧分享后重试"));}Ok(value.split(';').filter(|v|{let key=v.trim().split('=').next().unwrap_or("");key.starts_with("pan_file_")||key.starts_with("pan_share_")||key.starts_with("pan_paid_")}).map(str::trim).collect::<Vec<_>>().join("; "))}
async fn access(app:&App,j:&Job,h:&HeaderMap,permission:&str)->Result<Option<auth::Actor>>{
 // A new login/key cannot revive an already revoked credential that created this job.
 let original=original_actor(app,j).await?;
 if let Some(owner)=&original{
  if raw_bearer(h).is_empty(){let token=cookie(h,&format!("pan_zip_{}",j.job_id)).ok_or_else(AppError::forbidden)?;if j.key_hash.is_some()||j.token_hash.as_deref()!=Some(auth::token_hash(&token).as_str()){return Err(AppError::forbidden());}}
  else if j.key_hash.as_deref()!=Some(auth::token_hash(&raw_bearer(h)).as_str()){let current=actor(app,h).await?;if current.id()!=owner.id(){return Err(AppError::forbidden());}current.require(permission)?;}
  owner.require(permission)?;
 }else{let token=cookie(h,&format!("pan_zip_{}",j.job_id)).ok_or_else(AppError::forbidden)?;if j.token_hash.as_deref()!=Some(auth::token_hash(&token).as_str()){return Err(AppError::forbidden());}}
 if let Some(id)=j.share_id{let s=share(app,id).await?;if j.share_version!=Some(s.access_version){return Err(stopped());}require_share(app,&s,h,original.as_ref()).await?;}Ok(original)
}
fn content_actor(mut a:auth::Actor)->Result<auth::Actor>{
 a.require("pan:zip:download")?;
 // A pack-only API scope includes reading the owner's packed bytes; this clone never
 // escapes this service or grants access to the ordinary raw-file endpoint.
 if a.api_credential{a.permissions.insert("pan:file:download".into());}Ok(a)
}
async fn authorized_files(app:&App,j:&Job,h:&HeaderMap,a:Option<auth::Actor>)->Result<Vec<FileAccess>>{
 let a=a.map(content_actor).transpose()?;
 let records=manifest(app,&j.job_id).await?;if records.len()!=j.file_count as usize||records.is_empty()||records.len()>50{return Err(stopped());}
 let shared=match j.share_id{Some(id)=>{let s=share(app,id).await?;if j.share_version!=Some(s.access_version){return Err(stopped());}Some(s)},None=>None};let mut out=Vec::new();let mut total=0i64;
 for item in records{let f=if let Some(s)=&shared{shared_file(app,s,&item.file_id,h,a.clone()).await?}else{let owner=a.as_ref().ok_or_else(AppError::forbidden)?;owner.require("pan:zip:download")?;let f=pan_files::access_file(app,owner,&item.file_id,pan_files::FilePurpose::Download).await?;if f.user_id!=Some(owner.id()){return Err(AppError::forbidden());}f};
  if (item.sha256.is_some()&&f.sha256!=item.sha256)||item.md5.as_deref().is_some_and(|v|v!=f.md5)||item.sha256.is_none()&&item.md5.is_none()||f.byte_size!=item.byte_size{return Err(AppError(StatusCode::CONFLICT,"文件内容已变更，请重新打包".into()));}total=total.checked_add(f.byte_size).ok_or_else(stopped)?;out.push(f);
 }if total!=j.source_bytes||total>GIB{return Err(stopped());}Ok(out)
}
async fn create_owned(State(app):State<App>,headers:HeaderMap,Json(input):Json<ZipInput>)->Result<Response>{let a=actor(&app,&headers).await?;create_owned_zip(&app,&a,input.file_ids,&headers).await}
pub async fn owned_pack_info(app:&App,a:&auth::Actor,ids:Vec<String>)->Result<Value>{
 a.require("pan:zip:create")?;a.require("pan:zip:list")?;pan_accounts::require_bound_email(app,a).await?;
 let reader=content_actor(a.clone())?;let ids=unique_ids(&ids,50)?;let mut files=Vec::new();let mut total=0i64;
 for id in ids{let f=pan_files::access_file(app,&reader,&id,pan_files::FilePurpose::Download).await?;if f.user_id!=Some(a.id()){return Err(AppError::forbidden())}total=total.checked_add(f.byte_size).ok_or_else(stopped)?;if total>GIB{return Err(AppError::bad("打包原文件总量最多1GiB"))}crate::pan_storage::verify_object(app,&f).await?;files.push(json!({"fileId":f.file_id,"name":f.name,"size":f.byte_size}));}
 Ok(json!({"files":files,"fileCount":files.len(),"totalBytes":total,"maxFiles":50,"maxBytes":GIB,"canPack":true}))
}
pub async fn create_owned_zip(app:&App,a:&auth::Actor,ids:Vec<String>,headers:&HeaderMap)->Result<Response>{a.require("pan:zip:create")?;a.require("pan:zip:list")?;a.require("pan:zip:download")?;pan_accounts::require_bound_email(app,a).await?;let content_actor=content_actor(a.clone())?;let ids=unique_ids(&ids,50)?;let mut rows=Vec::new();for id in ids{let f=pan_files::access_file(app,&content_actor,&id,pan_files::FilePurpose::Download).await?;if f.user_id!=Some(a.id()){return Err(AppError::forbidden());}rows.push(f);}create_job(app,Some(a),None,rows,headers).await}
pub(super) async fn create_shared(State(app):State<App>,Path(code):Path<String>,headers:HeaderMap,Json(input):Json<ZipInput>)->Result<Response>{let s=by_code(&app,&code).await?;let a=if raw_bearer(&headers).is_empty(){None}else{Some(actor(&app,&headers).await?)};require_share(&app,&s,&headers,a.as_ref()).await?;let ids=if input.file_ids.is_empty(){items(&app,s.share_id).await?}else{input.file_ids};let ids=unique_ids(&ids,50)?;if let Some(a)=&a{a.require("pan:zip:create")?;a.require("pan:zip:download")?;}
 let mut rows=Vec::new();for id in ids{rows.push(shared_file(&app,&s,&id,&headers,a.clone()).await?);}create_job(&app,a.as_ref(),Some(&s),rows,&headers).await}
async fn create_job(app:&App,a:Option<&auth::Actor>,shared:Option<&Share>,files:Vec<FileAccess>,h:&HeaderMap)->Result<Response>{
 let _preflight=PREFLIGHT.get_or_init(||Arc::new(tokio::sync::Semaphore::new(2))).clone().try_acquire_owned().map_err(|_|AppError(StatusCode::TOO_MANY_REQUESTS,"打包预检繁忙，请稍后重试".into()))?;
 let total=files.iter().try_fold(0i64,|sum,f|sum.checked_add(f.byte_size)).ok_or_else(||AppError::bad("文件总量无效"))?;if files.is_empty()||files.len()>50||total>GIB{return Err(AppError::bad("单包最多 50 个文件，原始总量最多 1 GiB"));}
 // Verify all local/R2 entities before publishing the durable queued job.
 for f in &files{crate::pan_storage::verify_object(app,f).await?;}
 let raw=raw_bearer(h);if let Some(expected)=a{let current=if expected.api_credential{crate::pan_api::actor_from_key_hash(app,&auth::token_hash(&raw)).await?}else{actor(app,h).await?};if current.id()!=expected.id(){return Err(AppError::forbidden());}current.require("pan:zip:create")?;current.require("pan:zip:download")?;}if a.is_some()&&raw.is_empty(){return Err(AppError::forbidden());}let session=a.filter(|a|!a.api_credential).map(|_|auth::token_hash(&raw));let key=a.filter(|a|a.api_credential).map(|_|auth::token_hash(&raw));
 let auth_cipher=pan_accounts::seal(app,"zip-authorization",&json!({"cookie":selected_cookies(h)?}))?;
 cleanup_once(app,false).await?;
 let id=auth::random_hex(16);let token=auth::random_hex(32);let expiry=Utc::now().naive_utc()+chrono::Duration::seconds(retention());let owner=a.map(|a|a.id());
 let mut tx=app.pool.begin().await?;let reserved:i64=sqlx::query_scalar("SELECT reserved_bytes FROM pan_zip_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
 if reserved+RESERVATION>limit(){drop(tx);cleanup_once(app,true).await?;tx=app.pool.begin().await?;let used:i64=sqlx::query_scalar("SELECT reserved_bytes FROM pan_zip_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;if used+RESERVATION>limit(){return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"打包空间正在使用，请稍后重试".into()));}}
 let count:i64=if let Some(uid)=owner{sqlx::query_scalar("SELECT COUNT(*) FROM pan_zip_jobs WHERE user_id=? AND status IN('queued','processing')").bind(uid).fetch_one(&mut *tx).await?}else{sqlx::query_scalar("SELECT COUNT(*) FROM pan_zip_jobs WHERE user_id IS NULL AND status IN('queued','processing')").fetch_one(&mut *tx).await?};if count>=2{return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"已有打包任务排队，请完成或取消后再试".into()));}
 sqlx::query("INSERT INTO pan_zip_jobs(job_id,user_id,share_id,share_version,source_bytes,file_count,reserved_bytes,token_hash,session_hash,key_hash,auth_cipher,expires_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)").bind(&id).bind(owner).bind(shared.map(|s|s.share_id)).bind(shared.map(|s|s.access_version)).bind(total).bind(files.len() as i32).bind(RESERVATION).bind(if key.is_none(){Some(auth::token_hash(&token))}else{None}).bind(session).bind(&key).bind(auth_cipher).bind(expiry).execute(&mut *tx).await?;
 for(pos,f)in files.iter().enumerate(){sqlx::query("INSERT INTO pan_zip_items(job_id,file_id,position,name,byte_size,sha256,md5) VALUES(?,?,?,?,?,?,?)").bind(&id).bind(&f.file_id).bind(pos as i32).bind(&f.name).bind(f.byte_size).bind(&f.sha256).bind(&f.md5).execute(&mut *tx).await?;}
 sqlx::query("UPDATE pan_zip_budget SET reserved_bytes=reserved_bytes+? WHERE budget_id=1").bind(RESERVATION).execute(&mut *tx).await?;tx.commit().await?;let j=job(app,&id).await?;let mut response=Json(data(view(&j))).into_response();if key.is_none(){set_cookie(app,&mut response,&format!("pan_zip_{id}"),&token,retention())?;}Ok(response)
}
async fn status(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap)->Result<Json<Value>>{let mut j=job(&app,&id).await?;access(&app,&j,&headers,"pan:zip:list").await?;if j.expires_at<=Utc::now().naive_utc()&&!matches!(j.status.as_str(),"canceled"|"failed"){j.status="expired".into();}Ok(Json(data(view(&j))))}
async fn cancel(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap)->Result<Json<Value>>{let j=job(&app,&id).await?;access(&app,&j,&headers,"pan:zip:create").await?;sqlx::query("UPDATE pan_zip_jobs SET status='canceled',error='用户取消打包' WHERE job_id=? AND status IN('queued','processing','completed')").bind(&id).execute(&app.pool).await?;cleanup_job(&app,&id).await?;Ok(Json(data(json!({"jobId":id,"status":"canceled"}))))}

pub fn start(app:App){crate::drain::spawn(async move{while !crate::drain::stopping(){if let Err(e)=process_once(&app).await{tracing::warn!(message=%e.1,"zip worker iteration deferred");}if !crate::drain::pause(3).await { break; }}});}
struct WorkerLease{app:App,token:String}
impl Drop for WorkerLease{fn drop(&mut self){let app=self.app.clone();let token=self.token.clone();tokio::spawn(async move{let _=sqlx::query("UPDATE pan_zip_budget SET lease_token=NULL,lease_until=NULL WHERE budget_id=1 AND lease_token=?").bind(token).execute(&app.pool).await;});}}
async fn process_once(app:&App)->Result<()>{
 let token=auth::random_hex(16);if sqlx::query("UPDATE pan_zip_budget SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 45 MINUTE) WHERE budget_id=1 AND (lease_token IS NULL OR lease_until<NOW())").bind(&token).execute(&app.pool).await?.rows_affected()!=1{return Ok(());}let _worker=WorkerLease{app:app.clone(),token:token.clone()};
 // Expired writers are failed first; their bytes remain reserved until actual removal.
 sqlx::query("UPDATE pan_zip_jobs SET status='failed',error='打包进程中断，请重新创建任务',lease_token=NULL,lease_until=NULL WHERE status='processing' AND lease_until<NOW()").execute(&app.pool).await?;
 cleanup_once(app,false).await?;if crate::drain::stopping(){return Ok(())}let mut tx=app.pool.begin().await?;
 let row:Option<Job>=sqlx::query_as("SELECT * FROM pan_zip_jobs WHERE status='queued' AND expires_at>NOW() ORDER BY created_at,job_id LIMIT 1 FOR UPDATE").fetch_optional(&mut *tx).await?;let Some(mut j)=row else{tx.commit().await?;return Ok(())};
 sqlx::query("UPDATE pan_zip_jobs SET status='processing',lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 40 MINUTE),progress=1 WHERE job_id=?").bind(&token).bind(&j.job_id).execute(&mut *tx).await?;tx.commit().await?;j.status="processing".into();j.lease_token=Some(token.clone());
 let result=build(app,&j).await;
 if crate::drain::stopping() && result.is_err(){
  // build waits for its blocking writer before returning. Only discard files
  // while this job is still ours and no reader can observe the unpublished ZIP.
  let mut tx=app.pool.begin().await?;
  let owned:Option<String>=sqlx::query_scalar("SELECT lease_token FROM pan_zip_jobs WHERE job_id=? AND lease_token=? AND status='processing' FOR UPDATE")
      .bind(&j.job_id).bind(&token).fetch_optional(&mut *tx).await?;
  if owned.is_some(){
   for path in [temporary(&j.job_id),output(&j.job_id)]{
    match fs::remove_file(path).await{Ok(())=>(),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),Err(e)=>return Err(io_error(e))}
   }
   sqlx::query("UPDATE pan_zip_jobs SET status='queued',progress=0,lease_token=NULL,lease_until=NULL WHERE job_id=? AND lease_token=?")
       .bind(&j.job_id).bind(&token).execute(&mut *tx).await?;
   sqlx::query("UPDATE pan_zip_budget SET lease_token=NULL,lease_until=NULL WHERE budget_id=1 AND lease_token=?").bind(&token).execute(&mut *tx).await?;
   tx.commit().await?;
   return Ok(())
  }
  tx.commit().await?;
 }
 match result{Ok((bytes,sha))=>{let changed=sqlx::query("UPDATE pan_zip_jobs SET status='completed',zip_bytes=?,zip_sha256=?,progress=100,error='',lease_token=NULL,lease_until=NULL WHERE job_id=? AND status='processing' AND lease_token=? AND expires_at>NOW()").bind(bytes).bind(sha).bind(&j.job_id).bind(&token).execute(&app.pool).await?.rows_affected();if changed!=1{sqlx::query("UPDATE pan_zip_jobs SET lease_token=NULL,lease_until=NULL WHERE job_id=? AND lease_token=?").bind(&j.job_id).bind(&token).execute(&app.pool).await?;}},Err(e)=>{sqlx::query("UPDATE pan_zip_jobs SET status=IF(status='processing','failed',status),error=?,lease_token=NULL,lease_until=NULL WHERE job_id=? AND lease_token=?").bind(e.1.chars().take(500).collect::<String>()).bind(&j.job_id).bind(&token).execute(&app.pool).await?;}}
 cleanup_job(app,&j.job_id).await?;Ok(())
}
struct Cancellation(Arc<AtomicBool>);
impl Drop for Cancellation{fn drop(&mut self){self.0.store(true,Ordering::Release);}}
async fn still_processing(app:&App,j:&Job)->Result<()>{let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_zip_jobs WHERE job_id=? AND status='processing' AND lease_token=? AND expires_at>NOW()").bind(&j.job_id).bind(&j.lease_token).fetch_one(&app.pool).await?;if n==1{Ok(())}else{Err(stopped())}}
async fn build(app:&App,j:&Job)->Result<(i64,String)>{
 let started=Instant::now();let a=original_actor(app,j).await?;if let Some(a)=&a{a.require("pan:zip:create")?;}let h=auth_headers(app,j).await?;let files=authorized_files(app,j,&h,a).await?;let items=manifest(app,&j.job_id).await?;
 fs::create_dir_all(root()).await.map_err(io_error)?;let mut materialized=Vec::new();
 for(i,f)in files.iter().enumerate(){still_processing(app,j).await?;if started.elapsed().as_secs()>JOB_SECONDS{return Err(stopped());}
  let left=Duration::from_secs(JOB_SECONDS).saturating_sub(started.elapsed());let guard=tokio::select!{value=tokio::time::timeout(left.min(Duration::from_secs(120)),crate::pan_storage::materialize(app,f,GIB))=>value,_=crate::drain::handoff()=>return Err(stopped())}.map_err(|_|AppError::bad("读取源文件超时"))??;materialized.push(guard);
  sqlx::query("UPDATE pan_zip_jobs SET progress=? WHERE job_id=? AND lease_token=? AND status='processing'").bind(5+(i as i32+1)*35/files.len() as i32).bind(&j.job_id).bind(&j.lease_token).execute(&app.pool).await?;
 }
 still_processing(app,j).await?;let canceled=Arc::new(AtomicBool::new(false));let _cancel=Cancellation(canceled.clone());let flag=canceled.clone();let temp=temporary(&j.job_id);let final_path=output(&j.job_id);
 // The single blocking writer owns all materialization guards until copy/sync finishes.
 let mut writer=tokio::task::spawn_blocking(move||->Result<(i64,String)>{
  let out=std::fs::OpenOptions::new().write(true).read(true).create_new(true).open(&temp).map_err(io_error)?;let mut zip=zip::ZipWriter::new(out);let mut buffer=vec![0u8;128*1024];let mut names=HashSet::new();let mut bytes=0i64;
  for (item,source) in items.iter().zip(materialized.iter()){
   if flag.load(Ordering::Acquire)||started.elapsed().as_secs()>JOB_SECONDS{return Err(stopped());}
   let name=entry_name(&item.name,item.position,&mut names);zip.start_file(name,zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).map_err(|_|AppError::bad("无法创建ZIP目录"))?;
   let meta=std::fs::symlink_metadata(&source.path).map_err(io_error)?;if !meta.is_file()||meta.len()!=item.byte_size as u64{return Err(AppError::bad("源文件大小已变更"));}let mut input=std::fs::File::open(&source.path).map_err(io_error)?;let mut sha=Sha256::new();let mut md5=md5::Md5::new();let mut copied=0i64;
   loop{if flag.load(Ordering::Acquire)||started.elapsed().as_secs()>JOB_SECONDS{return Err(stopped());}let n=input.read(&mut buffer).map_err(io_error)?;if n==0{break;}copied+=n as i64;bytes+=n as i64;if copied>item.byte_size||bytes>GIB{return Err(AppError::bad("源文件超过申报总量"));}sha.update(&buffer[..n]);md5.update(&buffer[..n]);zip.write_all(&buffer[..n]).map_err(io_error)?;}
   if copied!=item.byte_size||item.sha256.as_deref().is_some_and(|v|v!=hex::encode(sha.finalize()))||item.md5.as_deref().is_some_and(|v|v!=hex::encode(md5.finalize()))||item.sha256.is_none()&&item.md5.is_none(){return Err(AppError::bad("源文件完整性校验失败"));}
  }
  let mut out=zip.finish().map_err(|_|AppError::bad("ZIP结束标记写入失败"))?;out.sync_all().map_err(io_error)?;let length=out.metadata().map_err(io_error)?.len();if length>RESERVATION as u64{return Err(AppError::bad("ZIP超过空间预留"));}
  std::io::Seek::seek(&mut out,std::io::SeekFrom::Start(0)).map_err(io_error)?;let mut sha=Sha256::new();loop{if flag.load(Ordering::Acquire)||started.elapsed().as_secs()>JOB_SECONDS{return Err(stopped());}let n=out.read(&mut buffer).map_err(io_error)?;if n==0{break;}sha.update(&buffer[..n]);}
  std::fs::rename(&temp,&final_path).map_err(io_error)?;std::fs::File::open(root()).and_then(|dir|dir.sync_all()).map_err(io_error)?;Ok((length as i64,hex::encode(sha.finalize())))
 });
 loop{tokio::select!{value=&mut writer=>{let result=value.map_err(|_|AppError::bad("ZIP写入进程失败"))??;still_processing(app,j).await?;let a=original_actor(app,j).await?;authorized_files(app,j,&h,a).await?;return Ok(result)},_=tokio::time::sleep(Duration::from_secs(1))=>{if crate::drain::stopping()||still_processing(app,j).await.is_err()||started.elapsed().as_secs()>JOB_SECONDS{canceled.store(true,Ordering::Release);let _=writer.await;return Err(stopped());}}}}
}
fn entry_name(name:&str,position:i32,names:&mut HashSet<String>)->String{let base=name.replace(['/', '\\'],"_").chars().filter(|c|!c.is_control()).take(180).collect::<String>();let base=if base.is_empty()||base=="."||base==".."{"file".to_owned()}else{base};if names.insert(base.to_lowercase()){return base;}let mut attempt=position+1;loop{let unique=format!("{attempt}-{base}");if names.insert(unique.to_lowercase()){return unique;}attempt+=1;}}

pub(super) async fn cleanup_once(app:&App,evict:bool)->Result<()>{
 sqlx::query("UPDATE pan_zip_jobs SET status='expired',error='打包保留期已结束' WHERE expires_at<=NOW() AND status IN('queued','processing','completed')").execute(&app.pool).await?;
 if evict{let used:i64=sqlx::query_scalar("SELECT reserved_bytes FROM pan_zip_budget WHERE budget_id=1").fetch_one(&app.pool).await?;if used+RESERVATION>limit(){sqlx::query("UPDATE pan_zip_jobs SET status='expired',error='打包缓存已回收，请重新打包' WHERE job_id=(SELECT job_id FROM (SELECT j.job_id FROM pan_zip_jobs j WHERE j.status='completed' AND NOT EXISTS(SELECT 1 FROM pan_zip_readers r WHERE r.job_id=j.job_id AND r.expires_at>NOW()) ORDER BY j.created_at LIMIT 1) c)").execute(&app.pool).await?;}}
 let ids:Vec<String>=sqlx::query_scalar("SELECT job_id FROM pan_zip_jobs WHERE status IN('failed','canceled','expired') AND cleaned_at IS NULL AND (lease_until IS NULL OR lease_until<NOW()) ORDER BY created_at LIMIT 100").fetch_all(&app.pool).await?;for id in ids{if let Err(e)=cleanup_job(app,&id).await{tracing::warn!(message=%e.1,"ZIP cleanup retained reservation");}}
 sqlx::query("DELETE FROM pan_zip_readers WHERE expires_at<NOW() LIMIT 500").execute(&app.pool).await?;sqlx::query("DELETE FROM pan_share_grants WHERE expires_at<NOW() LIMIT 500").execute(&app.pool).await?;
 let old:Vec<String>=sqlx::query_scalar("SELECT job_id FROM pan_zip_jobs WHERE cleaned_at IS NOT NULL AND reserved_bytes=0 AND updated_at<DATE_SUB(NOW(),INTERVAL 30 DAY) LIMIT 100").fetch_all(&app.pool).await?;for id in old{let mut tx=app.pool.begin().await?;sqlx::query("DELETE FROM pan_zip_items WHERE job_id=?").bind(&id).execute(&mut *tx).await?;sqlx::query("DELETE FROM pan_zip_jobs WHERE job_id=? AND cleaned_at IS NOT NULL AND reserved_bytes=0").bind(id).execute(&mut *tx).await?;tx.commit().await?;}
 // Output names are created only after committing their reservation. Unexpected files are
 // bounded-scanned and removed, never interpreted as published packages.
 if let Ok(mut dir)=fs::read_dir(root()).await{for _ in 0..500{let Some(entry)=dir.next_entry().await.map_err(io_error)?else{break};let name=entry.file_name().to_string_lossy().into_owned();let Some((id,ext))=name.rsplit_once('.')else{continue};if valid_id(id).is_err()||!matches!(ext,"zip"|"writing"){continue;}let exists:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_zip_jobs WHERE job_id=?").bind(id).fetch_one(&app.pool).await?;if exists==0{fs::remove_file(entry.path()).await.map_err(io_error)?;}}}Ok(())
}
async fn cleanup_job(app:&App,id:&str)->Result<()>{
 let token=auth::random_hex(16);let claimed=sqlx::query("UPDATE pan_zip_jobs j SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 5 MINUTE) WHERE job_id=? AND status IN('failed','canceled','expired') AND cleaned_at IS NULL AND (lease_until IS NULL OR lease_until<NOW()) AND NOT EXISTS(SELECT 1 FROM pan_zip_readers r WHERE r.job_id=j.job_id AND r.expires_at>NOW())").bind(&token).bind(id).execute(&app.pool).await?.rows_affected();if claimed!=1{return Ok(());}
 for path in [temporary(id),output(id)]{match fs::remove_file(path).await{Ok(())=>(),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),Err(e)=>return Err(io_error(e))}}
 let mut tx=app.pool.begin().await?;let budget:i64=sqlx::query_scalar("SELECT reserved_bytes FROM pan_zip_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;let owned:Option<i64>=sqlx::query_scalar("SELECT reserved_bytes FROM pan_zip_jobs WHERE job_id=? AND lease_token=? AND cleaned_at IS NULL FOR UPDATE").bind(id).bind(&token).fetch_optional(&mut *tx).await?;
 if let Some(bytes)=owned{if bytes>budget{return Err(AppError::bad("ZIP空间账本不一致，暂缓释放"));}sqlx::query("UPDATE pan_zip_budget SET reserved_bytes=reserved_bytes-? WHERE budget_id=1").bind(bytes).execute(&mut *tx).await?;sqlx::query("UPDATE pan_zip_jobs SET reserved_bytes=0,cleaned_at=NOW(),lease_token=NULL,lease_until=NULL,auth_cipher='' WHERE job_id=? AND lease_token=?").bind(id).bind(token).execute(&mut *tx).await?;}tx.commit().await?;Ok(())
}
struct ReaderLease{app:App,token:String}
impl Drop for ReaderLease{fn drop(&mut self){let app=self.app.clone();let token=self.token.clone();tokio::spawn(async move{let _=sqlx::query("DELETE FROM pan_zip_readers WHERE token=?").bind(token).execute(&app.pool).await;});}}
async fn download(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap,method:Method)->Result<Response>{
 let j=job(&app,&id).await?;let a=access(&app,&j,&headers,"pan:zip:download").await?;if j.expires_at<=Utc::now().naive_utc(){return Err(AppError(StatusCode::GONE,"打包已过期".into()));}if j.status!="completed"{return Err(AppError(StatusCode::CONFLICT,"打包尚未完成或已失效".into()));}authorized_files(&app,&j,&headers,a).await?;
 let token=auth::random_hex(16);let mut tx=app.pool.begin().await?;sqlx::query("SELECT budget_id FROM pan_zip_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;let live:Option<String>=sqlx::query_scalar("SELECT job_id FROM pan_zip_jobs WHERE job_id=? AND status='completed' AND expires_at>NOW() AND cleaned_at IS NULL AND lease_token IS NULL FOR UPDATE").bind(&id).fetch_optional(&mut *tx).await?;if live.is_none(){return Err(stopped());}
 let readers:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_zip_readers WHERE expires_at>NOW()").fetch_one(&mut *tx).await?;if readers>=32{return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"打包下载并发已满，请稍后重试".into()));}
 sqlx::query("INSERT INTO pan_zip_readers(token,job_id,expires_at) VALUES(?,?,DATE_ADD(NOW(),INTERVAL 35 MINUTE))").bind(&token).bind(&id).execute(&mut *tx).await?;tx.commit().await?;let guard=ReaderLease{app:app.clone(),token};
 let meta=fs::symlink_metadata(output(&id)).await.map_err(io_error)?;if !meta.is_file()||meta.len()!=j.zip_bytes as u64{return Err(AppError::bad("ZIP实体不完整，请重新打包"));}
 let etag=format!("\"{}\"",j.zip_sha256.as_deref().ok_or_else(stopped)?);let range=if headers.get(header::IF_RANGE).is_none_or(|v|v.to_str().ok()==Some(etag.as_str())){headers.get(header::RANGE).and_then(|v|v.to_str().ok())}else{None};let(start,length,partial)=match range_spec(range,j.zip_bytes as u64){Ok(v)=>v,Err(())=>{let mut r=StatusCode::RANGE_NOT_SATISFIABLE.into_response();r.headers_mut().insert(header::CONTENT_RANGE,HeaderValue::from_str(&format!("bytes */{}",j.zip_bytes)).unwrap());return Ok(r)}};
 let mut file=fs::File::open(output(&id)).await.map_err(io_error)?;file.seek(std::io::SeekFrom::Start(start)).await.map_err(io_error)?;
 let body=if method==Method::HEAD{drop(guard);Body::empty()}else{
  // Guard lives inside stream state. A slow/disconnected reader cannot make cleanup release
  // disk accounting while its still-open file descriptor consumes space. Hard stop at 30 min.
  let (send,receive)=tokio::sync::mpsc::channel::<std::result::Result<Bytes,std::io::Error>>(4);
  tokio::spawn(async move{let _guard=guard;let mut remaining=length;let started=Instant::now();
   while remaining>0 && started.elapsed()<Duration::from_secs(1800){let mut buffer=vec![0u8;(remaining as usize).min(128*1024)];
    let result=tokio::time::timeout(Duration::from_secs(60),file.read(&mut buffer)).await;
    let n=match result{Ok(Ok(n)) if n>0=>n,_=>{let _=tokio::time::timeout(Duration::from_secs(1),send.send(Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof,"ZIP stream unavailable")))).await;return}};
    buffer.truncate(n);remaining-=n as u64;
    if !matches!(tokio::time::timeout(Duration::from_secs(60),send.send(Ok(Bytes::from(buffer)))).await,Ok(Ok(()))){return;}
   }
  });
  let stream=futures_util::stream::unfold(receive,|mut receive|async move{receive.recv().await.map(|value|(value,receive))});Body::from_stream(stream)};
 if method!=Method::HEAD{if let Some(share)=j.share_id{sqlx::query("UPDATE pan_shares SET download_count=download_count+1,updated_at=updated_at WHERE share_id=?").bind(share).execute(&app.pool).await?;}}
 let mut r=Response::new(body);*r.status_mut()=if partial{StatusCode::PARTIAL_CONTENT}else{StatusCode::OK};let h=r.headers_mut();h.insert(header::CONTENT_LENGTH,HeaderValue::from_str(&length.to_string()).unwrap());h.insert(header::CONTENT_TYPE,HeaderValue::from_static("application/zip"));h.insert(header::CONTENT_DISPOSITION,HeaderValue::from_str(&format!("attachment; filename=\"rustpan-{id}.zip\"")).unwrap());h.insert(header::ACCEPT_RANGES,HeaderValue::from_static("bytes"));h.insert(header::ETAG,HeaderValue::from_str(&etag).unwrap());h.insert(header::CACHE_CONTROL,HeaderValue::from_static("private, no-store"));h.insert(header::X_CONTENT_TYPE_OPTIONS,HeaderValue::from_static("nosniff"));h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("sandbox; default-src 'none'"));h.insert("x-robots-tag",HeaderValue::from_static("noindex, nofollow, noarchive"));if partial{h.insert(header::CONTENT_RANGE,HeaderValue::from_str(&format!("bytes {}-{}/{}",start,start+length-1,j.zip_bytes)).unwrap());}Ok(r)
}
fn range_spec(value:Option<&str>,size:u64)->std::result::Result<(u64,u64,bool),()>{let Some(s)=value else{return Ok((0,size,false))};let(a,b)=s.strip_prefix("bytes=").ok_or(())?.split_once('-').ok_or(())?;if size==0||b.contains(','){return Err(());}if a.is_empty(){let n=b.parse::<u64>().map_err(|_|())?.min(size);if n==0{return Err(());}return Ok((size-n,n,true));}let a=a.parse::<u64>().map_err(|_|())?;let b=if b.is_empty(){size-1}else{b.parse::<u64>().map_err(|_|())?.min(size-1)};if a>=size||b<a{return Err(());}Ok((a,b-a+1,true))}
#[cfg(test)]mod tests{use super::*;#[test]fn names_and_ranges(){let mut names=HashSet::new();assert_eq!(entry_name("../a.txt",0,&mut names),".._a.txt");assert_eq!(entry_name("../a.txt",1,&mut names),"2-.._a.txt");assert_eq!(range_spec(Some("bytes=-3"),10),Ok((7,3,true)));assert!(range_spec(Some("bytes=1-3,5-6"),10).is_err());assert!(range_spec(Some("bytes=10-"),10).is_err());}}
