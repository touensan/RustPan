//! R2 -> Quark migration: bounded network streams; no materialize or filesystem cache.
use super::*;
use std::sync::{Arc,atomic::{AtomicU64,Ordering}};
pub(super) const MIGRATION_SECONDS:u64=6*3600;
// Protect every reference, including the recycle bin. Subscription starts/expiry are UTC.
const PAID:&str="EXISTS(SELECT 1 FROM pan_files f JOIN pan_membership m ON m.user_id=f.user_id WHERE f.object_id=o.object_id AND m.status='active' AND m.paid=1 AND m.starts_at<=NOW() AND (m.expires_at IS NULL OR m.expires_at>NOW()))";
// A completed review is required before transfer, including a blocked decision.
// Storage transfer never grants content access.
const MODERATION_OK:&str="NOT EXISTS(SELECT 1 FROM pan_files f WHERE f.object_id=o.object_id AND f.security_status NOT IN('normal','approved'))";
// Keep the object-id placeholder so the migration worker's bound argument stays valid.
const MIGRATION_MODERATION_REJECTED:&str=REVIEW_PENDING_SQL;

pub(super) async fn start(app:&App,a:&auth::Actor,i:&Input)->Result<Value>{
 a.require("pan:storage:migrate")?;let key=i.s("targetPool");let p=pool(app,&key).await?;
 if p.driver!="quark"||p.enabled!=1||p.read_only!=0||p.paid_only!=1{return Err(AppError::bad("请选择长期保存的可写夸克池"))}
 quark::config(app,&p).await?.health().await?;
 sqlx::query("INSERT INTO pan_storage_campaign(kind,target_pool,status,created_by) VALUES('inactive_paid_r2_to_quark',?,'active',?) ON DUPLICATE KEY UPDATE status='active'").bind(&key).bind(a.id()).execute(&app.pool).await?;
 tick(app).await?;
 let eligible=db::one(&app.pool,&format!("SELECT COUNT(*) eligible_objects,CAST(COALESCE(SUM(o.byte_size),0) AS SIGNED) eligible_bytes FROM pan_objects o JOIN pan_storage_pool p ON p.pool_key=o.storage_pool WHERE p.driver IN('s3','legacy_s3') AND o.ref_count>0 AND NOT {PAID} AND {MODERATION_OK}"),&[]).await?;
 Ok(eligible)
}
pub(super) async fn tick(app:&App)->Result<()>{
 let campaigns:Vec<(i64,String)>=sqlx::query_as("SELECT campaign_id,target_pool FROM pan_storage_campaign WHERE kind='inactive_paid_r2_to_quark' AND status='active'").fetch_all(&app.pool).await?;
 for (cid,key) in campaigns{
  let target=pool(app,&key).await?;if target.enabled!=1||target.read_only!=0||target.driver!="quark"{continue}
  let mut tx=app.pool.begin().await?;
  sqlx::query("SELECT lock_name FROM pan_storage_lock WHERE lock_name='migration_queue' FOR UPDATE").fetch_one(&mut *tx).await?;
  // Requeue only historical moderation cancellations that now satisfy the
  // explicitly authorized campaign policy. Existing target metadata stays in
  // place so a verified Quark copy can be checked and reused safely.
  sqlx::query(&format!("UPDATE pan_storage_migration m JOIN pan_objects o ON o.object_id=m.object_id JOIN pan_storage_pool p ON p.pool_key=o.storage_pool SET m.status='pending',m.attempts=0,m.lease_until=NULL,m.available_at=NOW(),m.last_error='',m.transfer_phase='pending',m.transfer_bytes=0,m.progress_at=NOW() WHERE m.campaign_id=? AND m.target_pool=? AND m.status='cancelled' AND m.last_error IN('RustPan 审核未通过，禁止迁往夸克','RustPan 审核未通过，已恢复 R2；夸克副本等待安全回收') AND p.driver IN('s3','legacy_s3') AND o.storage_state='ready' AND o.ref_count>0 AND NOT {PAID} AND {MODERATION_OK}"))
   .bind(cid).bind(&key).execute(&mut *tx).await?;
  let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_storage_migration WHERE status IN('pending','processing')").fetch_one(&mut *tx).await?;
  let room=(500-n).clamp(0,100);
  if room>0{
   // Exclude all existing rows BEFORE LIMIT: completed/failed rows cannot starve later files.
   for (order,limit) in [("o.byte_size DESC,o.object_id",(room+1)/2),("o.byte_size,o.object_id",room/2)]{
    sqlx::query(&format!("INSERT IGNORE INTO pan_storage_migration(object_id,target_pool,created_by,source_bytes,source_pool,campaign_id) SELECT o.object_id,?,0,o.byte_size,o.storage_pool,? FROM pan_objects o JOIN pan_storage_pool p ON p.pool_key=o.storage_pool WHERE p.driver IN('s3','legacy_s3') AND o.storage_state='ready' AND o.ref_count>0 AND NOT {PAID} AND {MODERATION_OK} AND NOT EXISTS(SELECT 1 FROM pan_storage_migration old WHERE old.object_id=o.object_id AND old.target_pool=?) ORDER BY {order} LIMIT ?"))
     .bind(&key).bind(cid).bind(&key).bind(limit).execute(&mut *tx).await?;
   }
   sqlx::query("INSERT IGNORE INTO pan_storage_migration_file(migration_id,file_id,name,extension,user_id,byte_size) SELECT m.migration_id,f.file_id,f.name,f.extension,f.user_id,f.byte_size FROM pan_storage_migration m JOIN pan_files f ON f.object_id=m.object_id WHERE m.campaign_id=? AND m.status='pending'").bind(cid).execute(&mut *tx).await?;
  }tx.commit().await?;
 }Ok(())
}
struct Heartbeat(tokio::task::JoinHandle<()>);
impl Drop for Heartbeat{fn drop(&mut self){self.0.abort();}}
fn heartbeat(app:&App,id:i64,source:i64,token:&str,bytes:Arc<AtomicU64>)->Heartbeat{
 let app=app.clone();let token=token.to_owned();Heartbeat(tokio::spawn(async move{loop{
  tokio::time::sleep(Duration::from_secs(2)).await;
  let updated=sqlx::query("UPDATE pan_objects SET lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE object_id=? AND lease_token=?").bind(source).bind(&token).execute(&app.pool).await;
  if !updated.is_ok_and(|r|r.rows_affected()==1){break}
  let _=sqlx::query("UPDATE pan_storage_migration SET transfer_bytes=?,progress_at=NOW(),lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE migration_id=? AND status='processing'").bind(bytes.load(Ordering::Relaxed)as i64).bind(id).execute(&app.pool).await;
 }}))
}
async fn phase(app:&App,id:i64,name:&str,bytes:&AtomicU64)->Result<()>{bytes.store(0,Ordering::Relaxed);sqlx::query("UPDATE pan_storage_migration SET transfer_phase=?,transfer_bytes=0,progress_at=NOW() WHERE migration_id=? AND status='processing'").bind(name).bind(id).execute(&app.pool).await?;Ok(())}
async fn source_response(app:&App,p:&Pool,source:&Object)->Result<reqwest::Response>{
 let s=s3_config(app,p).await?;
 let r=s.request(Method::GET,&source.object_path,&[],&hex::encode(Sha256::digest([])))?.timeout(Duration::from_secs(MIGRATION_SECONDS)).send().await.map_err(|_|unavailable())?;
 if r.status()!=StatusCode::OK||declared_length(&r)!=Some(source.byte_size as u64){return Err(AppError::bad("源对象不可读取或大小已改变"))}Ok(r)
}
const SOURCE_PART:u64=8*1024*1024;
fn source_network_error(stage:&str,e:reqwest::Error)->std::io::Error{
 // Never put a signed URL or upstream response text into task errors.
 std::io::Error::other(format!("R2 {stage}: timeout={} body={} connect={}",e.is_timeout(),e.is_body(),e.is_connect()))
}
async fn source_part(s:&S3,key:&str,start:u64,end:u64,total:u64,etag:Option<&str>)->std::io::Result<(axum::body::Bytes,String)>{
 use std::io::{Error,ErrorKind};
 let invalid=||Error::new(ErrorKind::InvalidData,"R2 object identity, range or length changed; source retained");
 let expected=end-start+1;
 let mut request=s.request(Method::GET,key,&[],&hex::encode(Sha256::digest([]))).map_err(|_|invalid())?
  .header(header::RANGE,format!("bytes={start}-{end}")).timeout(Duration::from_secs(90));
 if let Some(etag)=etag{request=request.header(header::IF_MATCH,etag);}
 let mut response=request.send().await.map_err(|e|source_network_error("range request",e))?;
 if matches!(response.status().as_u16(),408|429|500|502|503|504){return Err(Error::other(format!("R2 range HTTP {}",response.status().as_u16())))}
 let found=response.headers().get(header::ETAG).and_then(|v|v.to_str().ok()).filter(|v|!v.is_empty()).ok_or_else(invalid)?.to_owned();
 if response.status()!=StatusCode::PARTIAL_CONTENT||declared_length(&response)!=Some(expected)
  ||response.headers().get(header::CONTENT_RANGE).and_then(|v|v.to_str().ok())!=Some(format!("bytes {start}-{end}/{total}").as_str())
  ||etag.is_some_and(|v|v!=found){return Err(invalid())}
 let mut bytes=Vec::with_capacity(expected as usize);
 while let Some(chunk)=response.chunk().await.map_err(|e|source_network_error("range body",e))?{
  if bytes.len()+chunk.len()>expected as usize{return Err(invalid())}bytes.extend_from_slice(&chunk);
 }
 if bytes.len()!=expected as usize{return Err(Error::other("R2 range ended early"))}
 Ok((bytes.into(),found))
}
fn ranged_source(s:S3,key:String,total:u64)->impl futures_util::Stream<Item=std::io::Result<axum::body::Bytes>>+Send{
 futures_util::stream::try_unfold((s,key,0u64,None::<String>),move|(s,key,start,etag)|async move{
  if start>=total{return Ok(None)}
  let end=(start+SOURCE_PART).min(total)-1;
  let mut attempt=0;
  let (bytes,found)=loop{
   match source_part(&s,&key,start,end,total,etag.as_deref()).await{
    Ok(value)=>break value,
    Err(e) if attempt<2&&e.kind()!=std::io::ErrorKind::InvalidData=>{tokio::time::sleep(Duration::from_secs(1<<attempt)).await;attempt+=1;},
    Err(e)=>return Err(e),
   }
  };
  Ok(Some((bytes,(s,key,end+1,Some(found)))))
 })
}
async fn source_stream(app:&App,p:&Pool,source:&Object)->Result<std::pin::Pin<Box<dyn futures_util::Stream<Item=std::io::Result<axum::body::Bytes>>+Send>>>{
 if source.byte_size<=0{return Err(AppError::bad("源对象为空，保留源文件"))}
 Ok(Box::pin(ranged_source(s3_config(app,p).await?,source.object_path.clone(),source.byte_size as u64)))
}
async fn eligible(tx:&mut Transaction<'_,MySql>,source:i64)->Result<bool>{
 let count:i64=sqlx::query_scalar(&format!("SELECT COUNT(*) FROM pan_objects o WHERE o.object_id=? AND {PAID}")).bind(source).fetch_one(&mut **tx).await?;Ok(count==0)
}
async fn cancel(app:&App,id:i64)->Result<()>{sqlx::query("UPDATE pan_storage_migration SET status='cancelled',transfer_phase='cancelled',lease_until=NULL,last_error='当前存在有效付费用户引用，保留R2' WHERE migration_id=?").bind(id).execute(&app.pool).await?;Ok(())}

pub(super) async fn migrate(app:&App,id:i64,source_id:i64,key:&str)->Result<()>{
 let moderation_ok:i64=sqlx::query_scalar(MIGRATION_MODERATION_REJECTED).bind(source_id).fetch_one(&app.pool).await?;
 if moderation_ok!=0 { sqlx::query("UPDATE pan_storage_migration SET status='cancelled',transfer_phase='cancelled',lease_until=NULL,last_error='RustPan 审核未通过，禁止迁往夸克' WHERE migration_id=?").bind(id).execute(&app.pool).await?; return Ok(()) }
 let cid:Option<i64>=sqlx::query_scalar("SELECT campaign_id FROM pan_storage_migration WHERE migration_id=?").bind(id).fetch_one(&app.pool).await?;
 if cid.is_some(){let mut tx=app.pool.begin().await?;if !eligible(&mut tx,source_id).await?{drop(tx);return cancel(app,id).await}}
 let token=auth::random_hex(32);
 let n=sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE object_id=? AND storage_state='ready' AND (lease_until IS NULL OR lease_until<NOW())").bind(&token).bind(source_id).execute(&app.pool).await?.rows_affected();if n!=1{return Err(busy())}
 let guard=PreparedObject{object_id:source_id,lease_token:token.clone(),app:app.clone()};let source=object(app,source_id).await?;
 let from=pool(app,&source.storage_pool).await?;let target=pool(app,key).await?;
 if !matches!(from.driver.as_str(),"s3"|"legacy_s3")||target.driver!="quark"||target.enabled!=1||target.read_only!=0||target.paid_only!=1{return Err(AppError::bad("迁移必须从R2到长期夸克池"))}
 let q=quark::config(app,&target).await?;if q.read_only{return Err(AppError::forbidden())}
 let bytes=Arc::new(AtomicU64::new(0));let _heartbeat=heartbeat(app,id,source_id,&token,bytes.clone());
 sqlx::query("UPDATE pan_storage_migration SET source_pool=?,transfer_started_at=NOW(),transfer_bytes=0,progress_at=NOW() WHERE migration_id=?").bind(&source.storage_pool).bind(id).execute(&app.pool).await?;
 sqlx::query("INSERT IGNORE INTO pan_storage_migration_file(migration_id,file_id,name,extension,user_id,byte_size) SELECT ?,file_id,name,extension,user_id,byte_size FROM pan_files WHERE object_id=?").bind(id).bind(source_id).execute(&app.pool).await?;
 phase(app,id,"hashing",&bytes).await?;
 let mut r=source_stream(app,&from,&source).await?;let mut digest=legacy::Integrity::new(source.byte_size)?;let mut sha1=sha1::Sha1::new();
 while let Some(chunk)=r.next().await{let chunk=chunk.map_err(|e|AppError::bad(&e.to_string()))?;digest.update(&chunk)?;sha1.update(&chunk);bytes.fetch_add(chunk.len()as u64,Ordering::Relaxed);}
 let sha=digest.finish(source.sha256.as_deref().filter(|v|valid_sha(v)),Some(&source.md5))?;let sha1=hex::encode(sha1.finalize());
 let owner:Option<i64>=sqlx::query_scalar("SELECT MIN(user_id) FROM pan_files WHERE object_id=?").bind(source_id).fetch_one(&app.pool).await?;
 let target_token=auth::random_hex(32);let relative=s3_object_key(&q.prefix,key,owner,&sha,&auth::random_hex(12));
 let mut tx=app.pool.begin().await?;
 let current:Pool=sqlx::query_as(&format!("{POOL_SQL} WHERE pool_key=? FOR UPDATE")).bind(key).fetch_one(&mut *tx).await?;
 if current.enabled!=1||current.read_only!=0{return Err(unavailable())}
 let existing:Option<Object>=sqlx::query_as(&format!("{OBJECT_SQL} WHERE storage_pool=? AND sha256=? FOR UPDATE")).bind(key).bind(&sha).fetch_optional(&mut *tx).await?;
 let target_id=if let Some(o)=existing{if o.byte_size!=source.byte_size||o.read_only!=0||o.storage_state=="deleting"||o.lease_until.is_some_and(|t|t>Utc::now().naive_utc()){return Err(busy())}sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE object_id=?").bind(&target_token).bind(o.object_id).execute(&mut *tx).await?;o.object_id}else{
  let used:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_objects WHERE storage_pool=?").bind(key).fetch_one(&mut *tx).await?;
  if current.capacity_bytes>0&&used.saturating_add(source.byte_size)>current.capacity_bytes{return Err(AppError::bad("夸克池容量不足"))}
  sqlx::query("INSERT INTO pan_objects(storage_pool,sha256,md5,byte_size,object_path,storage_state,lease_token,lease_until) VALUES(?,?,?,?,?,'writing',?,DATE_ADD(NOW(),INTERVAL 30 MINUTE))").bind(key).bind(&sha).bind(&source.md5).bind(source.byte_size).bind(&relative).bind(&target_token).execute(&mut *tx).await?.last_insert_id()as i64
 };tx.commit().await?;
 let prepared=PreparedObject{object_id:target_id,lease_token:target_token.clone(),app:app.clone()};
 // Target has its own renewable lease; dropping either future stops its heartbeat.
 let _target_heartbeat={let app=app.clone();let token=target_token.clone();Heartbeat(tokio::spawn(async move{loop{tokio::time::sleep(Duration::from_secs(20)).await;let _=sqlx::query("UPDATE pan_objects SET lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE object_id=? AND lease_token=?").bind(target_id).bind(&token).execute(&app.pool).await;}}))};
 sqlx::query("UPDATE pan_storage_migration SET target_object_id=? WHERE migration_id=?").bind(target_id).bind(id).execute(&app.pool).await?;
 let dest=object(app,target_id).await?;
 if dest.storage_state!="ready"{
  if quark::is_striped(&dest.object_path){return Err(AppError::bad("已有分片目标未完成，请人工检查"))}
  phase(app,id,"copying",&bytes).await?;let r=source_stream(app,&from,&source).await?;let counter=bytes.clone();
  let stream=Box::pin(r.map(move|chunk|{if let Ok(ref b)=chunk{counter.fetch_add(b.len()as u64,Ordering::Relaxed);}chunk}));
  quark::upload_stream(app,&target,&dest.object_path,source.byte_size,&source.md5,&sha1,stream).await?;
 }
 phase(app,id,"verifying",&bytes).await?;
 if quark::is_striped(&dest.object_path){verify_digest(app,&target,&dest.object_path,source.byte_size,Some(&sha),Some(&source.md5),None).await?;}else{
  q.verify(&dest.object_path,source.byte_size).await?;let mut r=q.migration_get(&dest.object_path).await?;if r.status()!=StatusCode::OK{return Err(unavailable())}
  let mut digest=legacy::Integrity::new(source.byte_size)?;while let Some(b)=r.chunk().await.map_err(|_|unavailable())?{digest.update(&b)?;bytes.fetch_add(b.len()as u64,Ordering::Relaxed);}digest.finish(Some(&sha),Some(&source.md5))?;
 }
 sqlx::query("UPDATE pan_objects SET storage_state='ready',digest_state='sha256_verified',verified_at=NOW() WHERE object_id=? AND lease_token=?").bind(target_id).bind(&target_token).execute(&app.pool).await?;
 phase(app,id,"switching",&bytes).await?;
 let mut tx=app.pool.begin().await?;
 // Billing serializes entitlement changes on these rows; lock them before the object.
 let owners:Vec<i64>=sqlx::query_scalar("SELECT DISTINCT CAST(user_id AS SIGNED) FROM pan_files WHERE object_id=? AND user_id IS NOT NULL ORDER BY user_id").bind(source_id).fetch_all(&mut *tx).await?;
 for owner in owners{sqlx::query("SELECT principal FROM pan_user_storage WHERE user_id=? FOR UPDATE").bind(owner).fetch_optional(&mut *tx).await?;sqlx::query("SELECT user_id FROM pan_membership WHERE user_id=? FOR UPDATE").bind(owner).fetch_optional(&mut *tx).await?;}
 let locked:Object=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=? FOR UPDATE")).bind(source_id).fetch_one(&mut *tx).await?;
 if locked.object_version!=source.object_version||locked.lease_token.as_deref()!=Some(&token)||locked.lease_until.is_none_or(|v|v<=Utc::now().naive_utc()){return Err(busy())}
 if cid.is_some()&&!eligible(&mut tx,source_id).await?{drop(tx);return cancel(app,id).await}
 prepared.lock_for_reference(&mut tx).await?;
 let moved=sqlx::query("UPDATE pan_files SET object_id=?,updated_at=NOW() WHERE object_id=?").bind(target_id).bind(source_id).execute(&mut *tx).await?.rows_affected()as i64;
 sqlx::query("UPDATE pan_objects SET ref_count=(SELECT COUNT(*) FROM pan_files WHERE object_id=?),object_version=object_version+1,updated_at=NOW() WHERE object_id=?").bind(target_id).bind(target_id).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_objects SET ref_count=0,object_version=object_version+1,updated_at=NOW() WHERE object_id=?").bind(source_id).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_storage_migration SET status='completed',transfer_phase='completed',transfer_bytes=source_bytes,progress_at=NOW(),lease_until=NULL,verified_sha256=?,moved_references=?,last_error='' WHERE migration_id=? AND status='processing'").bind(&sha).bind(moved).bind(id).execute(&mut *tx).await?;
 sqlx::query("INSERT INTO pan_storage_cleanup_log(object_id,pool_key,action,byte_size,detail) VALUES(?,?,'migration_verified',?,'streamed R2 to Quark; independent SHA256 and MD5 verified; no local file cache')").bind(source_id).bind(key).bind(source.byte_size).execute(&mut *tx).await?;
 tx.commit().await?;prepared.release().await?;guard.release().await?;Ok(())
}

// Only a completed, independently verified campaign may retire a historical
// read-only source. Never relax the pool's global read-only protection.
async fn retire_one(app:&App)->Result<()>{
 let row:Option<(i64,i64,String)>=sqlx::query_as("SELECT o.object_id,m.target_object_id,CONVERT(m.verified_sha256 USING utf8mb4) FROM pan_storage_migration m JOIN pan_objects o ON o.object_id=m.object_id JOIN pan_objects d ON d.object_id=m.target_object_id JOIN pan_storage_pool p ON p.pool_key=o.storage_pool WHERE m.campaign_id IS NOT NULL AND m.status='completed' AND m.transfer_phase='completed' AND m.updated_at<DATE_SUB(NOW(),INTERVAL 24 HOUR) AND p.driver='legacy_s3' AND o.ref_count=0 AND d.storage_state='ready' AND d.digest_state='sha256_verified' AND d.sha256=m.verified_sha256 AND (o.lease_until IS NULL OR o.lease_until<NOW()) AND NOT EXISTS(SELECT 1 FROM pan_files f WHERE f.object_id=o.object_id) ORDER BY m.updated_at LIMIT 1").fetch_optional(&app.pool).await?;
 let Some((id,dest_id,sha))=row else{return Ok(())};
 let token=auth::random_hex(32);let n=sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE object_id=? AND ref_count=0 AND (lease_until IS NULL OR lease_until<NOW())").bind(&token).bind(id).execute(&app.pool).await?.rows_affected();if n!=1{return Ok(())}
 let source_guard=PreparedObject{object_id:id,lease_token:token.clone(),app:app.clone()};
 let result=async {
  let source=object(app,id).await?;let from=pool(app,&source.storage_pool).await?;
  if from.driver!="legacy_s3"||!matches!(from.pool_key.as_str(),"legacy_eu"|"legacy_default")||source.object_path.rsplit('/').next()!=Some(source.md5.as_str()){return Err(AppError::forbidden())}
  let dest_token=auth::random_hex(32);let n=sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE object_id=? AND storage_state='ready' AND (lease_until IS NULL OR lease_until<NOW())").bind(&dest_token).bind(dest_id).execute(&app.pool).await?.rows_affected();if n!=1{return Err(busy())}
  let dest_guard=PreparedObject{object_id:dest_id,lease_token:dest_token,app:app.clone()};let dest=object(app,dest_id).await?;let target=pool(app,&dest.storage_pool).await?;
  if target.driver!="quark"||dest.sha256.as_deref()!=Some(&sha)||dest.byte_size!=source.byte_size{return Err(AppError::forbidden())}
  let q=quark::config(app,&target).await?;let mut r=q.migration_get(&dest.object_path).await?;if r.status()!=StatusCode::OK{return Err(unavailable())}
  let mut hash=legacy::Integrity::new(source.byte_size)?;while let Some(b)=r.chunk().await.map_err(|_|unavailable())?{hash.update(&b)?;}hash.finish(Some(&sha),Some(&source.md5))?;
  // Re-read the old object to detect modifications outside RustPan before DELETE.
  let mut r=source_response(app,&from,&source).await?;
  let mut hash=legacy::Integrity::new(source.byte_size)?;while let Some(b)=r.chunk().await.map_err(|_|unavailable())?{hash.update(&b)?;}hash.finish(Some(&sha),Some(&source.md5))?;
  let mut tx=app.pool.begin().await?;let locked:Object=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=? FOR UPDATE")).bind(id).fetch_one(&mut *tx).await?;
  let refs:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_files WHERE object_id=?").bind(id).fetch_one(&mut *tx).await?;
  if refs!=0||locked.ref_count!=0||locked.lease_token.as_deref()!=Some(&token)||locked.lease_until.is_none_or(|t|t<=Utc::now().naive_utc()){return Err(busy())}
  dest_guard.lock_for_reference(&mut tx).await?;
  sqlx::query("UPDATE pan_objects SET storage_state='deleting' WHERE object_id=?").bind(id).execute(&mut *tx).await?;tx.commit().await?;
  let s=s3_config(app,&from).await?;if !source.object_path.starts_with(&s.prefix)||!legacy::valid_relative(&source.object_path){return Err(AppError::forbidden())}
  let r=s.request(Method::DELETE,&source.object_path,&[],&hex::encode(Sha256::digest([])))?.send().await.map_err(|_|unavailable())?;
  if !r.status().is_success(){return Err(AppError::bad("历史源回收未完成，保留对象记录"))}
  let mut tx=app.pool.begin().await?;
  sqlx::query("INSERT INTO pan_storage_cleanup_log(object_id,pool_key,action,byte_size,detail) VALUES(?,?,'campaign_source_deleted',?,'24h retention; source and Quark SHA256 reverified; immutable MD5-addressed historical source retired')").bind(id).bind(&source.storage_pool).bind(source.byte_size).execute(&mut *tx).await?;
  sqlx::query("DELETE FROM pan_objects WHERE object_id=? AND lease_token=? AND ref_count=0").bind(id).bind(&token).execute(&mut *tx).await?;tx.commit().await?;dest_guard.release().await?;Ok(())
 }.await;
 if result.is_err(){sqlx::query("UPDATE pan_objects SET storage_state='ready',lease_token=NULL,lease_until=DATE_ADD(NOW(),INTERVAL 1 HOUR) WHERE object_id=? AND lease_token=?").bind(id).bind(&token).execute(&app.pool).await?;}
 drop(source_guard);result
}
pub(super) fn start_cleanup(app:App){tokio::spawn(async move{loop{tokio::time::sleep(Duration::from_secs(10)).await;if !matches!(tokio::time::timeout(Duration::from_secs(25*60),retire_one(&app)).await,Ok(Ok(()))){tracing::warn!("verified campaign source cleanup deferred; source metadata retained")}}});}

#[cfg(test)]mod range_tests{
 use super::*;
 use axum::{Router,body::Body,http::Response,routing::get};
 #[tokio::test]async fn retries_same_range_and_rejects_changed_identity_or_range(){
  let calls=Arc::new(AtomicU64::new(0));let mode=Arc::new(AtomicU64::new(0));let matched=Arc::new(AtomicU64::new(0));
  let total=SOURCE_PART+3;
  let handler={let calls=calls.clone();let mode=mode.clone();let matched=matched.clone();move|headers:axum::http::HeaderMap|{
   let calls=calls.clone();let mode=mode.clone();let matched=matched.clone();async move{
    if calls.fetch_add(1,Ordering::Relaxed)==0{return Response::builder().status(503).body(Body::empty()).unwrap()}
    let raw=headers[header::RANGE].to_str().unwrap().strip_prefix("bytes=").unwrap();let (a,b)=raw.split_once('-').unwrap();let a=a.parse::<u64>().unwrap();let b=b.parse::<u64>().unwrap();
    if a>0{assert_eq!(headers[header::IF_MATCH],"\"stable\"");matched.fetch_add(1,Ordering::Relaxed);}
    let etag=if a>0&&mode.load(Ordering::Relaxed)==1{"\"changed\""}else{"\"stable\""};
    let reported_total=total+u64::from(mode.load(Ordering::Relaxed)==2);
    Response::builder().status(206).header(header::ETAG,etag).header(header::CONTENT_LENGTH,b-a+1)
     .header(header::CONTENT_RANGE,format!("bytes {a}-{b}/{reported_total}"))
     .body(Body::from(vec![42u8;(b-a+1)as usize])).unwrap()
   }
  }};
  let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
  let server=tokio::spawn(async move{axum::serve(listener,Router::new().route("/{*path}",get(handler))).await.unwrap()});
  let source=||S3{endpoint:reqwest::Url::parse(&format!("http://{addr}/")).unwrap(),region:"auto".into(),bucket:"test".into(),access:"test".into(),secret:"test".into(),prefix:"objects/".into(),read_only:true,client:reqwest::Client::builder().no_proxy().build().unwrap()};
  let chunks:Vec<_>=ranged_source(source(),"objects/file".into(),total).collect().await;
  assert_eq!(calls.load(Ordering::Relaxed),3);assert_eq!(matched.load(Ordering::Relaxed),1);
  assert_eq!(chunks.len(),2);assert_eq!(chunks[0].as_ref().unwrap().len(),SOURCE_PART as usize);assert_eq!(chunks[1].as_ref().unwrap().as_ref(),&[42,42,42]);
  mode.store(1,Ordering::Relaxed);
  let chunks:Vec<_>=ranged_source(source(),"objects/file".into(),total).collect().await;
  assert!(chunks[0].is_ok());assert_eq!(chunks[1].as_ref().unwrap_err().kind(),std::io::ErrorKind::InvalidData);
  mode.store(2,Ordering::Relaxed);
  let chunks:Vec<_>=ranged_source(source(),"objects/file".into(),total).collect().await;
  assert_eq!(chunks.len(),1);assert!(chunks[0].is_err());server.abort();
 }
}

#[cfg(test)]mod moderation_policy_tests{
 use super::*;
 #[test]fn only_approved_content_is_migratable(){
  assert!(MODERATION_OK.contains("'normal','approved'"));
  assert!(!MODERATION_OK.contains("'blocked'"));
  assert!(!MODERATION_OK.contains("'manual_review'"));
  assert!(MIGRATION_MODERATION_REJECTED.contains("object_id=?"));
  assert!(MIGRATION_MODERATION_REJECTED.contains("NOT IN"));
 }
}
