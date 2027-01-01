//! Private storage adapters, verified publication, bounded migration and reference-aware GC.
#[path="pan_legacy_storage.rs"] mod legacy;
#[path="pan_quark_webdav.rs"] mod quark;
#[path="pan_download_cache.rs"] mod download_cache;
use crate::{App, AppError, Input, Result, auth, data, db, pan_accounts, pan_files::{self,FileAccess}};
use axum::{Json, body::Body, http::{HeaderMap,HeaderValue,Method,StatusCode,header}, response::{IntoResponse,Redirect,Response}};
use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{NaiveDateTime,Utc};
use serde::Serialize;
use serde_json::{Value,json};
use futures_util::StreamExt;
use sha2::{Digest,Sha256};
use sqlx::{FromRow,MySql,QueryBuilder,Row,Transaction};
use std::{collections::{HashMap},path::{Path,PathBuf},time::Duration};
use tokio::{fs,io::{AsyncReadExt,AsyncWriteExt}};
use tokio_util::io::ReaderStream;

const BUFFER:usize=128*1024;
const PART:usize=8*1024*1024;
const OP_SECONDS:u64=900;
const LEASE_SECONDS:i64=1800;
const CACHE_LIMIT:i64=5*1024*1024*1024;
const OBJECT_LIMIT:i64=8*1024*1024*1024;
pub const S3_OBJECT_LIMIT:i64=5*1024*1024*1024*1024;
fn unavailable()->AppError{AppError(StatusCode::SERVICE_UNAVAILABLE,"存储服务暂不可用，请稍后重试".into())}
fn busy()->AppError{AppError(StatusCode::CONFLICT,"对象正在写入、迁移或清理，请稍后重试".into())}
fn io_error(_:std::io::Error)->AppError{unavailable()}
fn valid_key(s:&str)->bool{!s.is_empty()&&s.len()<=32&&s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'_')}
fn valid_sha(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn path(relative:&str)->Result<PathBuf>{
 let p=Path::new(relative);
 if p.is_absolute()||p.components().any(|c|!matches!(c,std::path::Component::Normal(_))){return Err(AppError::bad("对象路径无效"))}
 Ok(pan_files::data_root().join(p))
}
#[derive(Clone,FromRow,Serialize)]
struct Pool{pool_key:String,driver:String,name:String,enabled:i8,paid_only:i8,read_only:i8,config_ref:Option<i64>,capacity_bytes:i64,cleanup_enabled:i8,target_percent:i32,cleanup_batch:i32,idle_days:i32,fallback_pool:Option<String>,public_base_url:Option<String>,archive_downloads:i64}
const POOL_SQL:&str="SELECT pool_key,driver,name,enabled,paid_only,read_only,config_ref,capacity_bytes,cleanup_enabled,target_percent,cleanup_batch,idle_days,fallback_pool,public_base_url,archive_downloads FROM pan_storage_pool";
async fn pool(app:&App,key:&str)->Result<Pool>{sqlx::query_as(&format!("{POOL_SQL} WHERE pool_key=?")).bind(key).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)}
pub async fn pool_driver(app:&App,key:&str)->Result<String>{
 Ok(sqlx::query_scalar::<_,String>("SELECT driver FROM pan_storage_pool WHERE pool_key=?").bind(key).fetch_optional(&app.pool).await?.unwrap_or_default())
}
pub async fn pool_driver_in_tx(tx:&mut Transaction<'_,MySql>,key:&str)->Result<String>{
 Ok(sqlx::query_scalar::<_,String>("SELECT driver FROM pan_storage_pool WHERE pool_key=?").bind(key).fetch_optional(&mut **tx).await?.unwrap_or_default())
}
#[derive(Clone,FromRow)]
struct Object{object_id:i64,storage_pool:String,sha256:Option<String>,digest_state:String,md5:String,byte_size:i64,object_path:String,ref_count:i64,storage_state:String,read_only:i8,lease_token:Option<String>,lease_until:Option<NaiveDateTime>,object_version:i64}
const OBJECT_SQL:&str="SELECT object_id,storage_pool,sha256,digest_state,md5,byte_size,object_path,ref_count,storage_state,read_only,lease_token,lease_until,object_version FROM pan_objects";
async fn object(app:&App,id:i64)->Result<Object>{sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=?")).bind(id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)}

// Only approved references may leave local review storage for Quark.
pub(super) const REVIEW_PENDING_SQL:&str="SELECT COUNT(*) FROM pan_files WHERE object_id=? AND security_status NOT IN('normal','approved')";
async fn review_staging_pool(app:&App,target:&Pool)->Result<Pool>{
 let key=format!("review_{}",&hex::encode(Sha256::digest(target.pool_key.as_bytes()))[..20]);
 let mut tx=app.pool.begin().await?;
 sqlx::query("INSERT IGNORE INTO pan_storage_pool(pool_key,driver,name,enabled,paid_only,read_only,capacity_bytes,cleanup_enabled) VALUES(?,'local','本机审核暂存',1,?,0,0,0)").bind(&key).bind(target.paid_only).execute(&mut *tx).await?;
 sqlx::query("INSERT IGNORE INTO pan_review_staging_pool(pool_key,target_pool) VALUES(?,?)").bind(&key).bind(&target.pool_key).execute(&mut *tx).await?;
 tx.commit().await?;pool(app,&key).await
}

/// A10 is the owner of effective entitlement; expired assignments never select a paid pool.
pub async fn select_pool(app:&App,user_id:Option<i64>)->Result<String>{
 if let Some(id)=user_id{
  let effective=crate::pan_billing::effective(app,id).await?;
  if effective.enabled!=1{return Err(AppError::forbidden())}
  if effective.paid{let p=pool(app,&effective.storage_pool).await?;if p.enabled!=1||p.read_only==1||p.paid_only!=1{return Err(unavailable())}return Ok(p.pool_key)}
  let key:Option<String>=sqlx::query_scalar("SELECT a.pool_key FROM pan_storage_assignment a JOIN sys_user u ON u.user_id=a.user_id WHERE a.user_id=? AND a.source='admin_test' AND a.expires_at>NOW() AND u.status='0' AND u.delete_time IS NULL").bind(id).fetch_optional(&app.pool).await?;
  if let Some(key)=key{let p=pool(app,&key).await?;if p.enabled!=1||p.read_only==1{return Err(unavailable())}return Ok(key)}
 }
 Ok("free_local".into())
}

/// Recheck an upload's pool after taking the user's quota lock. Membership may
/// have expired while an object was being transferred; unpublished bytes cannot grant rights.
pub async fn validate_prepared_pool_in_tx(tx:&mut Transaction<'_,MySql>,user_id:Option<i64>,e:&crate::pan_billing::Effective,object_id:i64)->Result<()>{
 let mut expected=if e.paid{e.storage_pool.clone()}else{"free_local".into()};
 if !e.paid{if let Some(uid)=user_id{let assignment:Option<String>=sqlx::query_scalar("SELECT pool_key FROM pan_storage_assignment WHERE user_id=? AND source='admin_test' AND expires_at>NOW()").bind(uid).fetch_optional(&mut **tx).await?;if let Some(v)=assignment{expected=v;}}}
 let chosen:Pool=sqlx::query_as(&format!("{POOL_SQL} WHERE pool_key=?")).bind(&expected).fetch_optional(&mut **tx).await?.ok_or_else(unavailable)?;
 if chosen.enabled!=1||chosen.read_only!=0||(e.paid&&chosen.paid_only!=1){return Err(AppError::bad("当前有效存储池不可写"))}
 let actual:String=sqlx::query_scalar("SELECT storage_pool FROM pan_objects WHERE object_id=?").bind(object_id).fetch_one(&mut **tx).await?;
 if actual!=expected&&chosen.driver=="quark"{
  let staged:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_review_staging_pool m JOIN pan_storage_pool p ON p.pool_key=m.pool_key WHERE m.pool_key=? AND m.target_pool=? AND p.driver='local' AND p.enabled=1 AND p.read_only=0 AND p.paid_only=?").bind(&actual).bind(&expected).bind(chosen.paid_only).fetch_one(&mut **tx).await?;
  if staged==1{return Ok(())}
 }
 if actual!=expected{let fallback=chosen.fallback_pool.as_deref()==Some(actual.as_str())&&chosen.paid_only==1;let valid:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_storage_pool WHERE pool_key=? AND driver='local' AND paid_only=1 AND enabled=1 AND read_only=0").bind(&actual).fetch_one(&mut **tx).await?;if !fallback||valid!=1{return Err(AppError::bad("套餐或存储池已变化，请重新创建上传"))}}
 Ok(())
}

/// Retain this guard through the final file/quota transaction. It never owns merged_path.
pub struct PreparedObject{pub object_id:i64,pub lease_token:String,app:App}
impl PreparedObject{
 pub async fn lock_for_reference(&self,tx:&mut Transaction<'_,MySql>)->Result<i64>{
  let row:Option<(String,Option<String>,Option<NaiveDateTime>)>=sqlx::query_as("SELECT storage_state,lease_token,lease_until FROM pan_objects WHERE object_id=? FOR UPDATE").bind(self.object_id).fetch_optional(&mut **tx).await?;
  let Some((state,token,until))=row else{return Err(busy())};
  if state!="ready"||token.as_deref()!=Some(&self.lease_token)||!until.is_some_and(|t|t>Utc::now().naive_utc()){return Err(busy())}Ok(self.object_id)
 }
 pub async fn release(&self)->Result<()>{release_object(&self.app,self.object_id,&self.lease_token).await}
}
impl Drop for PreparedObject{fn drop(&mut self){let app=self.app.clone();let id=self.object_id;let token=self.lease_token.clone();tokio::spawn(async move{let _=release_object(&app,id,&token).await;});}}
async fn release_object(app:&App,id:i64,token:&str)->Result<()>{sqlx::query("UPDATE pan_objects SET lease_token=NULL,lease_until=NULL,updated_at=NOW() WHERE object_id=? AND lease_token=?").bind(id).bind(token).execute(&app.pool).await?;Ok(())}

pub async fn prepare_upload(app:&App,user_id:Option<i64>,merged_path:&Path,sha:&str,md5:&str,size:i64)->Result<PreparedObject>{
 let key=select_pool(app,user_id).await?;
 let target=pool(app,&key).await?;
 if target.driver=="quark"&&pan_files::available_disk_bytes(pan_files::data_root()).await?<size.saturating_add(20*1024*1024*1024){return Err(AppError(StatusCode::INSUFFICIENT_STORAGE,"本机审核暂存空间不足，请稍后上传".into()))}
 let p=if target.driver=="quark"{review_staging_pool(app,&target).await?}else{target};
 match prepare_in_pool(app,&p,user_id,merged_path,sha,md5,size).await{
  Ok(v)=>Ok(v),Err(e)=>{
   // Fallback is explicit and stays in the paid class; free users never spill into private pools.
   if p.paid_only==1&&matches!(p.driver.as_str(),"s3"|"quark")&&e.0==StatusCode::SERVICE_UNAVAILABLE{
    if let Some(fallback)=&p.fallback_pool{let p2=pool(app,fallback).await?;if p2.driver=="local"&&p2.paid_only==1{return prepare_in_pool(app,&p2,user_id,merged_path,sha,md5,size).await}}
   }Err(e)
  }
 }
}
/// Caller must already verify owner, non-deletion and approved content. This only reuses
/// an object in the user's currently effective pool and holds a lease until reference commit.
pub async fn prepare_reference(app:&App,user_id:Option<i64>,row:&FileAccess)->Result<PreparedObject>{
 let key=select_pool(app,user_id).await?;
 if key!=row.storage_pool||!row.sha256.as_deref().is_some_and(valid_sha){return Err(AppError::bad("当前存储池已变化，请重新上传文件"))}
 let p=pool(app,&key).await?;if p.enabled!=1||p.read_only!=0{return Err(AppError::bad("当前存储池不可写"))}
 if p.driver=="s3"&&s3_config(app,&p).await?.read_only{return Err(AppError::bad("该远端来源只读，请使用独立私有存储池"))}
 if p.driver=="quark"&&quark::config(app,&p).await?.read_only{return Err(AppError::bad("该夸克连接只读"))}
 let token=auth::random_hex(32);let mut tx=app.pool.begin().await?;
 let current:Object=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=? FOR UPDATE")).bind(row.object_id).fetch_optional(&mut *tx).await?.ok_or_else(AppError::missing)?;
 if current.storage_state!="ready"||current.digest_state!="sha256_verified"||current.read_only!=0||current.storage_pool!=key||current.sha256!=row.sha256||current.byte_size!=row.byte_size||current.lease_until.is_some_and(|t|t>Utc::now().naive_utc()){return Err(busy())}
 sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL ? SECOND) WHERE object_id=?").bind(&token).bind(LEASE_SECONDS).bind(row.object_id).execute(&mut *tx).await?;tx.commit().await?;
 let guard=PreparedObject{object_id:row.object_id,lease_token:token,app:app.clone()};
 tokio::time::timeout(Duration::from_secs(45),verify_object(app,row)).await.map_err(|_|unavailable())??;Ok(guard)
}
fn s3_object_key(prefix:&str,pool_key:&str,user_id:Option<i64>,sha:&str,generation:&str)->String{
 let owner=user_id.filter(|id|*id>0).map(|id|format!("users/{id}")).unwrap_or_else(||"shared".into());
 format!("{}/{owner}/objects/{pool_key}/{}/{}-{generation}",prefix.trim_end_matches('/'),&sha[..2],sha)
}
async fn prepare_in_pool(app:&App,p:&Pool,user_id:Option<i64>,source:&Path,sha:&str,md5:&str,size:i64)->Result<PreparedObject>{
 let size_limit=if p.driver=="s3"{S3_OBJECT_LIMIT}else{OBJECT_LIMIT};
 if p.enabled!=1||p.read_only==1||!["local","s3","quark"].contains(&p.driver.as_str())||!valid_sha(sha)||md5.len()!=32||size<1||size>size_limit{return Err(AppError::bad("存储池或对象参数无效"))}
 let meta=fs::symlink_metadata(source).await.map_err(io_error)?;
 if !meta.is_file()||meta.len()!=size as u64{return Err(AppError::bad("合并文件大小无效"))}
 // A new DB object gets a new physical generation. An old timed-out DELETE can never
 // race a later object having the same digest; deduplication still uses (pool, sha256).
 let generation=auth::random_hex(12);
 let relative=if p.driver=="local"{format!("objects/{}/{}/{}-{}",p.pool_key,&sha[..2],sha,generation)}else if p.driver=="quark"{let q=quark::config(app,p).await?;if q.read_only{return Err(AppError::bad("该夸克连接只读"))}let key=s3_object_key(&q.prefix,&p.pool_key,user_id,sha,&generation);if size as u64>=quark::STRIPE_MIN{quark::striped_key(key)}else{key}}else{let s=s3_config(app,p).await?;if s.read_only{return Err(AppError::bad("该远端来源只读，请使用独立私有存储池"))}s3_object_key(&s.prefix,&p.pool_key,user_id,sha,&generation)};
 let token=auth::random_hex(32);
 let mut capacity_retry=false;
 let id=loop{
  let mut tx=app.pool.begin().await?;
  let current:Pool=sqlx::query_as(&format!("{POOL_SQL} WHERE pool_key=? FOR UPDATE")).bind(&p.pool_key).fetch_one(&mut *tx).await?;
  if current.enabled!=1||current.read_only==1{return Err(unavailable())}
  let row:Option<Object>=sqlx::query_as(&format!("{OBJECT_SQL} WHERE storage_pool=? AND sha256=? FOR UPDATE")).bind(&p.pool_key).bind(sha).fetch_optional(&mut *tx).await?;
  if let Some(o)=row{
   if o.storage_state=="deleting"{return Err(busy())}
   if o.byte_size!=size||o.read_only==1{return Err(AppError::bad("现有对象摘要或大小冲突"))}
   if o.lease_until.is_some_and(|v|v>Utc::now().naive_utc()){return Err(busy())}
   sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL ? SECOND) WHERE object_id=?").bind(&token).bind(LEASE_SECONDS).bind(o.object_id).execute(&mut *tx).await?;
   tx.commit().await?;break o.object_id
  }
  let used:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_objects WHERE storage_pool=?").bind(&p.pool_key).fetch_one(&mut *tx).await?;
  if current.capacity_bytes>0&&used.saturating_add(size)>current.capacity_bytes{
   tx.rollback().await?;
   if !capacity_retry&&p.pool_key=="free_local"&&current.cleanup_enabled==1{capacity_retry=true;cleanup_free_pool(app,&current,size,false).await?;continue}
   return Err(AppError(StatusCode::INSUFFICIENT_STORAGE,"存储池容量不足；回收站和重复引用仍受保护".into()))
  }
  let id=sqlx::query("INSERT INTO pan_objects(storage_pool,sha256,md5,byte_size,object_path,storage_state,lease_token,lease_until) VALUES(?,?,?,?,?,'writing',?,DATE_ADD(NOW(),INTERVAL ? SECOND))")
   .bind(&p.pool_key).bind(sha).bind(md5).bind(size).bind(&relative).bind(&token).bind(LEASE_SECONDS).execute(&mut *tx).await?.last_insert_id() as i64;
  tx.commit().await?;break id
 };
 let prepared=PreparedObject{object_id:id,lease_token:token.clone(),app:app.clone()};
 let write=async{
  let existing=object(app,id).await?;
  if existing.storage_state=="ready"{verify_digest(app,p,&existing.object_path,size,Some(sha),Some(md5),None).await?;return Ok::<(),AppError>(())}
  let relative=existing.object_path.clone(); // Resume a failed write using its recorded generation.
  if p.driver=="local"{
   let target=path(&relative)?;fs::create_dir_all(target.parent().unwrap()).await.map_err(io_error)?;
   match fs::hard_link(source,&target).await{Ok(())=>(),Err(e)if e.kind()==std::io::ErrorKind::AlreadyExists=>(),Err(_)=>{
    // This object's durable lease excludes another writer. A deterministic sidecar can
    // also be reclaimed after process death by object GC or the next lease holder.
    let temporary=target.with_extension("writing");let _=fs::remove_file(&temporary).await;
    let _temporary_guard=LocalTemporary{path:temporary.clone(),app:app.clone(),object_id:id,token:token.clone()};
    let copy=async{let mut input=fs::File::open(source).await.map_err(io_error)?;let mut output=fs::OpenOptions::new().create_new(true).write(true).open(&temporary).await.map_err(io_error)?;
     let copied=tokio::io::copy(&mut input,&mut output).await.map_err(io_error)?;if copied!=size as u64{return Err(unavailable())}output.sync_all().await.map_err(io_error)?;
     fs::rename(&temporary,&target).await.map_err(io_error)?;Ok::<(),AppError>(())}.await;
    let _=fs::remove_file(&temporary).await;copy?;
   }}
   fs::File::open(target.parent().unwrap()).await.map_err(io_error)?.sync_all().await.map_err(io_error)?;
  }else if p.driver=="quark"{quark::upload(app,p,&relative,source,size).await?;}else{s3_upload(app,p,&relative,source,size,sha).await?;}
  verify_digest(app,p,&relative,size,Some(sha),Some(md5),None).await?;
  sqlx::query("UPDATE pan_objects SET storage_state='ready',verified_at=NOW(),updated_at=NOW() WHERE object_id=? AND lease_token=?")
   .bind(id).bind(&token).execute(&app.pool).await?;Ok(())
 };
 tokio::time::timeout(Duration::from_secs(OP_SECONDS),write).await.map_err(|_|unavailable())??;
 Ok(prepared)
}

struct S3{endpoint:reqwest::Url,region:String,bucket:String,access:String,secret:String,prefix:String,read_only:bool,client:reqwest::Client}
async fn s3_config(app:&App,p:&Pool)->Result<S3>{
 let cfg=pan_accounts::integration_config(app,"storage").await?;
 let v=cfg["r2"].as_array().and_then(|a|a.iter().find(|v|Some(db::num(&v["legacyId"]))==p.config_ref)).ok_or_else(unavailable)?;
 if !v["enabled"].as_bool().unwrap_or(false){return Err(unavailable())}
 let endpoint=reqwest::Url::parse(&db::scalar(&v["endpoint"])).map_err(|_|unavailable())?;
 let local_test=crate::env("RUOYI_TEST_MODE","false")=="true"&&matches!(endpoint.host_str(),Some("127.0.0.1"|"localhost"|"[::1]"));
 if (endpoint.scheme()!="https"&&!local_test)||!endpoint.username().is_empty()||endpoint.password().is_some()||endpoint.query().is_some()||endpoint.fragment().is_some()||endpoint.path()!="/"{return Err(unavailable())}
 let bucket=db::scalar(&v["bucket"]);let prefix=db::scalar(&v["objectPrefix"]);
 let legacy_source=p.driver=="legacy_s3"&&p.read_only==1&&v["legacyReadOnly"]==true&&v["readOnly"]==true;
 if p.driver=="legacy_s3"&&!legacy_source{return Err(unavailable())}
 if bucket.is_empty()||!bucket.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'.')||(!legacy_source&&!prefix.starts_with("rustpan/"))||!legacy::valid_relative(prefix.trim_end_matches('/'))||prefix.len()>120||!prefix.is_ascii(){return Err(unavailable())}
 let access=db::scalar(&v["accessKeyId"]);let secret=db::scalar(&v["secretAccessKey"]);if access.is_empty()||secret.is_empty(){return Err(unavailable())}
 let client=reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(300)).build().map_err(|_|unavailable())?;
 let region=v["region"].as_str().filter(|s|!s.is_empty()).unwrap_or("auto").to_string();
 let read_only=legacy_source||v["readOnly"].as_bool().unwrap_or(false)||v["publicExposure"].as_bool().unwrap_or(false)||!db::scalar(&v["publicUrl"]).is_empty();
 Ok(S3{endpoint,region,bucket,access,secret,prefix:format!("{}/",prefix.trim_end_matches('/')),read_only,client})
}
fn encode(s:&str,slash:bool)->String{let mut out=String::new();for b in s.bytes(){if b.is_ascii_alphanumeric()||b"-_.~".contains(&b)||(slash&&b==b'/'){out.push(b as char)}else{out.push_str(&format!("%{b:02X}"))}}out}
pub(crate) fn hmac(key:&[u8],message:&[u8])->Vec<u8>{
 let mut k=[0u8;64];if key.len()>64{k[..32].copy_from_slice(&Sha256::digest(key))}else{k[..key.len()].copy_from_slice(key)}
 let mut inner=Sha256::new();inner.update(k.map(|b|b^0x36));inner.update(message);let mut outer=Sha256::new();outer.update(k.map(|b|b^0x5c));outer.update(inner.finalize());outer.finalize().to_vec()
}
impl S3{
 fn request(&self,method:Method,key:&str,query:&[(&str,String)],payload_hash:&str)->Result<reqwest::RequestBuilder>{
  if (!(method==Method::HEAD&&key.is_empty())&&(!legacy::valid_relative(key)||!key.starts_with(&self.prefix)))||self.read_only&&method!=Method::GET&&method!=Method::HEAD{return Err(AppError::forbidden())}
  let uri=format!("/{}/{}",self.bucket,encode(key,true));let mut params:Vec<(String,String)>=query.iter().map(|(k,v)|(encode(k,false),encode(v,false))).collect();params.sort();
  let query=params.iter().map(|(k,v)|format!("{k}={v}")).collect::<Vec<_>>().join("&");
  let origin=self.endpoint.as_str().trim_end_matches('/');let url=format!("{origin}{uri}{}",if query.is_empty(){String::new()}else{format!("?{query}")});
  let host=self.endpoint.host_str().ok_or_else(unavailable)?;let host=if let Some(port)=self.endpoint.port(){format!("{host}:{port}")}else{host.to_string()};
  let now=Utc::now();let date=now.format("%Y%m%d").to_string();let time=now.format("%Y%m%dT%H%M%SZ").to_string();
  let canonical=format!("{}\n{}\n{}\nhost:{}\nx-amz-content-sha256:{}\nx-amz-date:{}\n\nhost;x-amz-content-sha256;x-amz-date\n{}",method.as_str(),uri,query,host,payload_hash,time,payload_hash);
  let scope=format!("{date}/{}/s3/aws4_request",self.region);let to_sign=format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}",hex::encode(Sha256::digest(canonical.as_bytes())));
  let k_date=hmac(format!("AWS4{}",self.secret).as_bytes(),date.as_bytes());let k_region=hmac(&k_date,self.region.as_bytes());let k_service=hmac(&k_region,b"s3");let signing=hmac(&k_service,b"aws4_request");
  let signature=hex::encode(hmac(&signing,to_sign.as_bytes()));
  Ok(self.client.request(method,url).header("x-amz-date",time).header("x-amz-content-sha256",payload_hash).header(header::AUTHORIZATION,format!("AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature={signature}",self.access,scope)))
 }
 async fn empty(&self,method:Method,key:&str,query:&[(&str,String)])->Result<reqwest::Response>{self.request(method,key,query,&hex::encode(Sha256::digest([])))?.send().await.map_err(|_|unavailable())}
}
async fn response_text(mut response:reqwest::Response)->Result<String>{let mut data=Vec::new();while let Some(chunk)=response.chunk().await.map_err(|_|unavailable())?{if data.len()+chunk.len()>128*1024{return Err(unavailable())}data.extend_from_slice(&chunk)}String::from_utf8(data).map_err(|_|unavailable())}
fn xml_value(xml:&str,name:&str)->Result<String>{
 let mut reader=quick_xml::Reader::from_str(xml);reader.config_mut().trim_text(true);let mut selected=false;
 loop{match reader.read_event(){Ok(quick_xml::events::Event::Start(e))=>selected=e.local_name().as_ref()==name.as_bytes(),Ok(quick_xml::events::Event::Text(e))if selected=>return e.decode().map(|s|s.into_owned()).map_err(|_|unavailable()),Ok(quick_xml::events::Event::Eof)=>return Err(unavailable()),Err(_)=>return Err(unavailable()),_=>{}}}
}
fn declared_length(response:&reqwest::Response)->Option<u64>{response.headers().get(header::CONTENT_LENGTH)?.to_str().ok()?.parse().ok()}
async fn s3_upload(app:&App,p:&Pool,key:&str,source:&Path,size:i64,sha:&str)->Result<()>{
 let s=s3_config(app,p).await?;if s.read_only||!key.starts_with(&s.prefix){return Err(AppError::forbidden())}
 if size<=PART as i64{
  let file=fs::File::open(source).await.map_err(io_error)?;
  let r=s.request(Method::PUT,key,&[],sha)?.header(header::CONTENT_LENGTH,size).body(reqwest::Body::wrap_stream(ReaderStream::with_capacity(file,BUFFER))).send().await.map_err(|_|unavailable())?;
  if !r.status().is_success(){return Err(unavailable())}return Ok(())
 }
 let r=s.empty(Method::POST,key,&[("uploads",String::new())]).await?;if !r.status().is_success(){return Err(unavailable())}
 let upload=xml_value(&response_text(r).await?,"UploadId")?;
 if upload.is_empty()||upload.len()>2048{return Err(unavailable())}
 let recorded=sqlx::query("INSERT INTO pan_storage_multipart(pool_key,object_path,upload_id,expires_at) VALUES(?,?,?,DATE_ADD(NOW(),INTERVAL 30 MINUTE))")
  .bind(&p.pool_key).bind(key).bind(&upload).execute(&app.pool).await;
 let id=match recorded{Ok(r)=>r.last_insert_id(),Err(e)=>{let _=s.empty(Method::DELETE,key,&[("uploadId",upload.clone())]).await;return Err(e.into())}};
 let work=async{
  let mut file=fs::File::open(source).await.map_err(io_error)?;let mut remaining=size;let mut part_number=1;let mut xml=String::from("<CompleteMultipartUpload>");
  while remaining>0{
   let count=remaining.min(PART as i64)as usize;let mut buf=vec![0u8;count];file.read_exact(&mut buf).await.map_err(io_error)?;
   let hash=hex::encode(Sha256::digest(&buf));let r=s.request(Method::PUT,key,&[("partNumber",part_number.to_string()),("uploadId",upload.clone())],&hash)?.header(header::CONTENT_LENGTH,count).body(buf).send().await.map_err(|_|unavailable())?;
   if !r.status().is_success(){return Err(unavailable())}let etag=r.headers().get(header::ETAG).and_then(|v|v.to_str().ok()).ok_or_else(unavailable)?;
   xml.push_str(&format!("<Part><PartNumber>{part_number}</PartNumber><ETag>{}</ETag></Part>",quick_xml::escape::escape(etag)));remaining-=count as i64;part_number+=1;
  }
  xml.push_str("</CompleteMultipartUpload>");let hash=hex::encode(Sha256::digest(xml.as_bytes()));
  let r=s.request(Method::POST,key,&[("uploadId",upload.clone())],&hash)?.header(header::CONTENT_TYPE,"application/xml").body(xml).send().await.map_err(|_|unavailable())?;
  if !r.status().is_success(){return Err(unavailable())}let body=response_text(r).await?;if body.contains("<Error")||xml_value(&body,"ETag").is_err(){return Err(unavailable())}Ok(())
 }.await;
 if work.is_err(){let abort=s.empty(Method::DELETE,key,&[("uploadId",upload.clone())]).await;if !abort.is_ok_and(|r|r.status().is_success()||r.status()==StatusCode::NOT_FOUND){return work}}
 sqlx::query("DELETE FROM pan_storage_multipart WHERE multipart_id=?").bind(id as i64).execute(&app.pool).await?;work
}

/// Start a streaming R2/S3 multipart upload so paid R2 uploads never stage full files on local disk.
pub async fn begin_s3_multipart(app:&App,user_id:Option<i64>,pool_key:&str,upload_id:&str,size:i64)->Result<(String,String)>{
 let p=pool(app,pool_key).await?;
 if p.enabled!=1||p.read_only!=0||p.driver!="s3"||size<1||size>S3_OBJECT_LIMIT{return Err(AppError::bad("目标存储池不支持流式分片上传"))}
 if p.capacity_bytes>0{
  let used:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_objects WHERE storage_pool=?").bind(&p.pool_key).fetch_one(&app.pool).await?;
  if used.saturating_add(size)>p.capacity_bytes{return Err(AppError(StatusCode::INSUFFICIENT_STORAGE,"存储池容量不足，请联系管理员或清理文件".into()))}
 }
 let s=s3_config(app,&p).await?;
 if s.read_only{return Err(AppError::bad("该远端来源只读，请使用独立私有存储池"))}
 let generation=auth::random_hex(12);
 let object_path=s3_object_key(&s.prefix,&p.pool_key,user_id,upload_id,&generation);
 let r=s.empty(Method::POST,&object_path,&[("uploads",String::new())]).await?;
 if !r.status().is_success(){return Err(unavailable())}
 let remote_upload_id=xml_value(&response_text(r).await?,"UploadId")?;
 if remote_upload_id.is_empty()||remote_upload_id.len()>2048{return Err(unavailable())}
 if let Err(e)=sqlx::query("INSERT INTO pan_storage_multipart(pool_key,object_path,upload_id,expires_at) VALUES(?,?,?,DATE_ADD(NOW(),INTERVAL 25 HOUR))")
  .bind(&p.pool_key).bind(&object_path).bind(&remote_upload_id).execute(&app.pool).await {
  let _=s.empty(Method::DELETE,&object_path,&[("uploadId",remote_upload_id.clone())]).await;
  return Err(e.into());
 }
 Ok((object_path,remote_upload_id))
}

pub async fn upload_s3_part(app:&App,pool_key:&str,object_path:&str,remote_upload_id:&str,part_number:i32,bytes:Vec<u8>,sha256:&str)->Result<String>{
 if part_number<1||part_number>10_000{return Err(AppError::bad("远端分片序号超出限制"))}
 let p=pool(app,pool_key).await?;
 if p.enabled!=1||p.read_only!=0||p.driver!="s3"{return Err(unavailable())}
 let s=s3_config(app,&p).await?;
 if s.read_only||!object_path.starts_with(&s.prefix){return Err(AppError::forbidden())}
 let len=bytes.len();
 let r=s.request(Method::PUT,object_path,&[("partNumber",part_number.to_string()),("uploadId",remote_upload_id.to_owned())],sha256)?
  .header(header::CONTENT_LENGTH,len).body(bytes).send().await.map_err(|_|unavailable())?;
 if !r.status().is_success(){return Err(unavailable())}
 let etag=r.headers().get(header::ETAG).and_then(|v|v.to_str().ok()).map(str::trim).filter(|v|!v.is_empty()).ok_or_else(unavailable)?;
 Ok(etag.to_owned())
}

pub async fn complete_s3_multipart(app:&App,pool_key:&str,object_path:&str,remote_upload_id:&str,parts:&[(i32,String)],size:i64,sha256:Option<&str>,md5:&str)->Result<PreparedObject>{
 if parts.is_empty()||size<1||size>S3_OBJECT_LIMIT||md5.len()!=32{return Err(AppError::bad("远端分片合并参数无效"))}
 let p=pool(app,pool_key).await?;
 if p.enabled!=1||p.read_only!=0||p.driver!="s3"{return Err(unavailable())}
 let s=s3_config(app,&p).await?;
 if s.read_only||!object_path.starts_with(&s.prefix){return Err(AppError::forbidden())}
 let mut xml=String::from("<CompleteMultipartUpload>");
 for (part_number,etag) in parts {
  xml.push_str(&format!("<Part><PartNumber>{part_number}</PartNumber><ETag>{}</ETag></Part>",quick_xml::escape::escape(etag)));
 }
 xml.push_str("</CompleteMultipartUpload>");
 let xml_hash=hex::encode(Sha256::digest(xml.as_bytes()));
 let r=s.request(Method::POST,object_path,&[("uploadId",remote_upload_id.to_owned())],&xml_hash)?
  .header(header::CONTENT_TYPE,"application/xml").body(xml).send().await.map_err(|_|unavailable())?;
 if !r.status().is_success(){return Err(unavailable())}
 let body=response_text(r).await?;
 if body.contains("<Error")||xml_value(&body,"ETag").is_err(){return Err(unavailable())}
 // Verify final object exists on R2 with exact declared byte length without re-downloading gigabytes.
 let head=s.empty(Method::HEAD,object_path,&[]).await?;
 if !head.status().is_success()||declared_length(&head)!=Some(size as u64){return Err(unavailable())}
 let _=sqlx::query("DELETE FROM pan_storage_multipart WHERE pool_key=? AND object_path=? AND upload_id=?")
  .bind(&p.pool_key).bind(object_path).bind(remote_upload_id).execute(&app.pool).await;
 let verified_sha=sha256.filter(|v|valid_sha(v));
 let token=auth::random_hex(32);
 let mut tx=app.pool.begin().await?;
 let current:Pool=sqlx::query_as(&format!("{POOL_SQL} WHERE pool_key=? FOR UPDATE")).bind(&p.pool_key).fetch_one(&mut *tx).await?;
 if current.enabled!=1||current.read_only!=0{return Err(unavailable())}
 if let Some(sha)=verified_sha{
  let existing:Option<Object>=sqlx::query_as(&format!("{OBJECT_SQL} WHERE storage_pool=? AND sha256=? FOR UPDATE")).bind(&p.pool_key).bind(sha).fetch_optional(&mut *tx).await?;
  if let Some(o)=existing{
   if o.storage_state=="ready"&&o.byte_size==size&&o.read_only==0&&!o.lease_until.is_some_and(|v|v>Utc::now().naive_utc()){
    sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL ? SECOND) WHERE object_id=?")
     .bind(&token).bind(LEASE_SECONDS).bind(o.object_id).execute(&mut *tx).await?;
    tx.commit().await?;
    // Duplicate single-part upload: remove newly uploaded physical key after reusing canonical object.
    if o.object_path!=object_path{let _=s.empty(Method::DELETE,object_path,&[]).await;}
    return Ok(PreparedObject{object_id:o.object_id,lease_token:token,app:app.clone()});
   }
  }
 }
 let (store_sha,digest_state)=if let Some(sha)=verified_sha{(Some(sha),"sha256_verified")}else{(None,"r2_multipart")};
 let inserted=sqlx::query("INSERT INTO pan_objects(storage_pool,sha256,digest_state,md5,byte_size,object_path,storage_state,lease_token,lease_until,verified_at) VALUES(?,?,?,?,?,?,'ready',?,DATE_ADD(NOW(),INTERVAL ? SECOND),NOW())")
  .bind(&p.pool_key).bind(store_sha).bind(digest_state).bind(md5).bind(size).bind(object_path).bind(&token).bind(LEASE_SECONDS).execute(&mut *tx).await;
 let object_id=match inserted{
  Ok(res)=>res.last_insert_id() as i64,
  Err(_)=>{
   // Fallback if a concurrent identical sha256 raced the unique index: store without sha256.
   sqlx::query("INSERT INTO pan_objects(storage_pool,sha256,digest_state,md5,byte_size,object_path,storage_state,lease_token,lease_until,verified_at) VALUES(?,NULL,'r2_multipart',?,?,?,'ready',?,DATE_ADD(NOW(),INTERVAL ? SECOND),NOW())")
    .bind(&p.pool_key).bind(md5).bind(size).bind(object_path).bind(&token).bind(LEASE_SECONDS).execute(&mut *tx).await?.last_insert_id() as i64
  }
 };
 tx.commit().await?;
 Ok(PreparedObject{object_id,lease_token:token,app:app.clone()})
}

pub async fn abort_s3_multipart(app:&App,pool_key:&str,object_path:&str,remote_upload_id:&str)->Result<()>{
 let p=pool(app,pool_key).await?;
 if p.read_only!=0||p.driver!="s3"{return Ok(())}
 let s=s3_config(app,&p).await?;
 if s.read_only||!object_path.starts_with(&s.prefix){return Ok(())}
 let r=s.empty(Method::DELETE,object_path,&[("uploadId",remote_upload_id.to_owned())]).await?;
 if !r.status().is_success()&&r.status()!=StatusCode::NOT_FOUND{return Err(unavailable())}
 let _=sqlx::query("DELETE FROM pan_storage_multipart WHERE pool_key=? AND object_path=? AND upload_id=?")
  .bind(&p.pool_key).bind(object_path).bind(remote_upload_id).execute(&app.pool).await;
 Ok(())
}

/// Fetch bounded leading bytes from an object (used for async moderation of oversized R2 objects).
pub async fn fetch_prefix_bytes(app:&App,row:&FileAccess,max_bytes:usize)->Result<Vec<u8>>{
 if row.byte_size<1||max_bytes==0{return Ok(Vec::new())}
 let want=(row.byte_size as u64).min(max_bytes as u64);
 let p=pool(app,&row.storage_pool).await?;
 if p.driver=="local"||p.driver=="legacy_local"{
  let file=if p.driver=="legacy_local"{legacy::open(&row.object_path).await?}else{fs::File::open(path(&row.object_path)?).await.map_err(io_error)?};
  let mut out=Vec::with_capacity(want as usize);
  file.take(want).read_to_end(&mut out).await.map_err(io_error)?;
  return Ok(out);
 }
 if p.driver=="quark"{
  let q=quark::config(app,&p).await?;
  let mut r=q.read(&row.object_path,false,Some((0,want-1))).await?;
  if !matches!(r.status(),StatusCode::OK|StatusCode::PARTIAL_CONTENT){return Err(unavailable())}
  let mut out=Vec::with_capacity(want as usize);
  while let Some(chunk)=r.chunk().await.map_err(|_|unavailable())?{
   let room=(want as usize).saturating_sub(out.len());
   if room==0{break}
   out.extend_from_slice(&chunk[..chunk.len().min(room)]);
  }
  return Ok(out);
 }
 let s=s3_config(app,&p).await?;
 let mut r=s.request(Method::GET,&row.object_path,&[],&hex::encode(Sha256::digest([])))?
  .header(header::RANGE,format!("bytes=0-{}",want-1)).send().await.map_err(|_|unavailable())?;
 if !matches!(r.status(),StatusCode::OK|StatusCode::PARTIAL_CONTENT){return Err(unavailable())}
 let mut out=Vec::with_capacity(want as usize);
 while let Some(chunk)=r.chunk().await.map_err(|_|unavailable())?{
  let room=(want as usize).saturating_sub(out.len());
  if room==0{break}
  out.extend_from_slice(&chunk[..chunk.len().min(room)]);
 }
 Ok(out)
}

async fn verify_digest(app:&App,p:&Pool,key:&str,size:i64,sha:Option<&str>,md5:Option<&str>,mut output:Option<&mut fs::File>)->Result<String>{
 verify_digest_inner(app,p,key,size,sha,md5,false,output.as_deref_mut()).await
}
async fn verify_digest_inner(app:&App,p:&Pool,key:&str,size:i64,sha:Option<&str>,md5:Option<&str>,length_only:bool,mut output:Option<&mut fs::File>)->Result<String>{
 let mut digest=legacy::Integrity::new(size)?;
 if p.driver=="local"||p.driver=="legacy_local"{
  let mut file=if p.driver=="legacy_local"{if p.read_only!=1{return Err(unavailable())}legacy::open(key).await?}else{fs::File::open(path(key)?).await.map_err(io_error)?};
  let meta=file.metadata().await.map_err(io_error)?;if !meta.is_file()||meta.len()!=size as u64{return Err(unavailable())}
  let mut buf=vec![0u8;BUFFER];
  loop{let n=file.read(&mut buf).await.map_err(io_error)?;if n==0{break}digest.update(&buf[..n])?;if let Some(out)=output.as_deref_mut(){out.write_all(&buf[..n]).await.map_err(io_error)?;}}
 }else if p.driver=="quark"{
  let q=quark::config(app,p).await?;q.verify(key,size).await?;
  // Materialized inspection inputs also use bounded parallel ranges. Each
  // chunk is validated and the complete output still passes SHA256/MD5 below.
  if quark::is_striped(key)||(output.is_some()&&size>=64*1024*1024){
   let mut chunks=Box::pin(q.parallel_chunks(key,0,size as u64,size as u64));
   while let Some(chunk)=chunks.next().await{let chunk=chunk?;digest.update(&chunk)?;if let Some(out)=output.as_deref_mut(){out.write_all(&chunk).await.map_err(io_error)?;}}
  }else{
   let mut r=q.get(key,None).await?;if r.status()!=StatusCode::OK{return Err(unavailable())}
   while let Some(chunk)=r.chunk().await.map_err(|_|unavailable())?{digest.update(&chunk)?;if let Some(out)=output.as_deref_mut(){out.write_all(&chunk).await.map_err(io_error)?;}}
  }
 }else{
  let s=s3_config(app,p).await?;let mut r=s.empty(Method::GET,key,&[]).await?;if r.status()!=StatusCode::OK||declared_length(&r)!=Some(size as u64){return Err(unavailable())}
  while let Some(chunk)=r.chunk().await.map_err(|_|unavailable())?{digest.update(&chunk)?;if let Some(out)=output.as_deref_mut(){out.write_all(&chunk).await.map_err(io_error)?;}}
 }
 if length_only{digest.finish_length_only()}else{digest.finish(sha,md5)}
}

struct LocalTemporary{path:PathBuf,app:App,object_id:i64,token:String}
impl Drop for LocalTemporary{fn drop(&mut self){let path=self.path.clone();let app=self.app.clone();let id=self.object_id;let token=self.token.clone();tokio::spawn(async move{
 let work=async{let mut tx=app.pool.begin().await?;let held:Option<Option<String>>=sqlx::query_scalar("SELECT lease_token FROM pan_objects WHERE object_id=? FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
  if held.flatten().as_deref()==Some(&token){let _=fs::remove_file(path).await;}tx.commit().await?;Ok::<(),AppError>(())}.await;let _=work;
});}}
pub struct Materialized{pub path:PathBuf,pub sha256:String,cache_id:Option<String>,app:App,renew:Option<tokio::task::JoinHandle<()>>}
impl Drop for Materialized{fn drop(&mut self){if let Some(task)=self.renew.take(){task.abort()}if let Some(id)=self.cache_id.clone(){let app=self.app.clone();let path=self.path.clone();tokio::spawn(async move{let removed=match fs::remove_file(path).await{Ok(())=>true,Err(e)=>e.kind()==std::io::ErrorKind::NotFound};if removed{let _=sqlx::query("DELETE FROM pan_storage_cache WHERE cache_id=?").bind(id).execute(&app.pool).await;}});}}}
pub async fn materialize(app:&App,row:&FileAccess,max_bytes:i64)->Result<Materialized>{
 if row.byte_size<1||row.byte_size>max_bytes||row.byte_size>CACHE_LIMIT{return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"文件超过本任务的暂存大小限制".into()))}
 let p=pool(app,&row.storage_pool).await?;
 if p.driver.starts_with("legacy_"){let o=object(app,row.object_id).await?;if p.read_only!=1||o.read_only!=1||o.storage_state!="ready"{return Err(unavailable())}}
 if p.driver=="local"{verify_object(app,row).await?;return Ok(Materialized{path:path(&row.object_path)?,sha256:row.sha256.clone().ok_or_else(unavailable)?,cache_id:None,app:app.clone(),renew:None})}
 let id=auth::random_hex(16);let relative=format!("storage-cache/{id}.tmp");
 let mut tx=app.pool.begin().await?;sqlx::query("SELECT lock_name FROM pan_storage_lock WHERE lock_name='cache' FOR UPDATE").fetch_one(&mut *tx).await?;
 let used:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_storage_cache").fetch_one(&mut *tx).await?;
 if used.saturating_add(row.byte_size)>CACHE_LIMIT{return Err(AppError(StatusCode::INSUFFICIENT_STORAGE,"文件暂存队列繁忙，请稍后重试".into()))}
 sqlx::query("INSERT INTO pan_storage_cache(cache_id,object_id,byte_size,cache_path,expires_at) VALUES(?,?,?,?,DATE_ADD(NOW(),INTERVAL 30 MINUTE))").bind(&id).bind(row.object_id).bind(row.byte_size).bind(&relative).execute(&mut *tx).await?;tx.commit().await?;
 let renew_app=app.clone();let renew_id=id.clone();let renew=tokio::spawn(async move{let mut timer=tokio::time::interval(Duration::from_secs(60));loop{timer.tick().await;let _=sqlx::query("UPDATE pan_storage_cache SET expires_at=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE cache_id=?").bind(&renew_id).execute(&renew_app.pool).await;}});
 let mut guard=Materialized{path:path(&relative)?,sha256:String::new(),cache_id:Some(id),app:app.clone(),renew:Some(renew)};
 fs::create_dir_all(guard.path.parent().unwrap()).await.map_err(io_error)?;
 let mut out=fs::OpenOptions::new().create_new(true).write(true).open(&guard.path).await.map_err(io_error)?;
 let digest_state:Option<String>=sqlx::query_scalar("SELECT digest_state FROM pan_objects WHERE object_id=?").bind(row.object_id).fetch_optional(&app.pool).await?;
 let is_r2_multipart=digest_state.as_deref()==Some("r2_multipart")&&row.sha256.is_none();
 let expected_md5=if is_r2_multipart{None}else{Some(row.md5.as_str())};
 guard.sha256=tokio::time::timeout(Duration::from_secs(OP_SECONDS),verify_digest_inner(app,&p,&row.object_path,row.byte_size,row.sha256.as_deref(),expected_md5,is_r2_multipart,Some(&mut out))).await.map_err(|_|unavailable())??;
 out.sync_all().await.map_err(io_error)?;Ok(guard)
}
pub async fn verify_object(app:&App,row:&FileAccess)->Result<()>{
 let o=object(app,row.object_id).await?;if o.storage_state!="ready"{return Err(unavailable())}
 let p=pool(app,&row.storage_pool).await?;
 if p.driver=="legacy_local"{if p.read_only!=1||o.read_only!=1{return Err(unavailable())}let meta=legacy::open(&row.object_path).await?.metadata().await.map_err(io_error)?;if !meta.is_file()||meta.len()!=row.byte_size as u64{return Err(unavailable())}}
 else if p.driver=="local"{let meta=fs::symlink_metadata(path(&row.object_path)?).await.map_err(io_error)?;if !meta.is_file()||meta.len()!=row.byte_size as u64{return Err(unavailable())}}
 else if p.driver=="quark"{let q=quark::config(app,&p).await?;q.verify(&row.object_path,row.byte_size).await?}
 else{let s=s3_config(app,&p).await?;let r=s.empty(Method::HEAD,&row.object_path,&[]).await?;if !r.status().is_success()||declared_length(&r)!=Some(row.byte_size as u64){return Err(unavailable())}}
 Ok(())
}

pub async fn serve_content(app:&App,row:&FileAccess,headers:&HeaderMap,head:bool,inline:bool)->Result<Response>{
 pan_files::ensure_content_allowed(row)?;if row.deleted_at.is_some(){return Err(AppError(StatusCode::GONE,"文件已删除".into()))}
 if !head && crate::pan_regional::requested(headers) {
  let destination=pool(app,&row.storage_pool).await?;
  let connection=crate::env("RUSTPAN_REGIONAL_QUARK_CONNECTION", "").parse::<i64>().ok();
  if destination.enabled==1 && destination.driver=="quark" && connection.is_some() && destination.config_ref==connection {
   quark::config(app,&destination).await?.validate_key(&row.object_path)?;
   let etag=pan_files::content_etag(row);
   let range=if headers.get(header::IF_RANGE).is_none_or(|v|!etag.starts_with("W/")&&v.to_str().ok()==Some(&etag)) {
    headers.get(header::RANGE).and_then(|v|v.to_str().ok())
   }else{None};
   if let Ok((offset,length,partial))=parse_range(range,row.byte_size as u64) {
    if let Some(response)=crate::pan_regional::handoff(row,headers,inline,etag,offset,length,partial) {
     sqlx::query("UPDATE pan_objects SET last_access_at=NOW() WHERE object_id=? AND (last_access_at IS NULL OR last_access_at<DATE_SUB(NOW(),INTERVAL 1 MINUTE))").bind(row.object_id).execute(&app.pool).await?;
     return Ok(response);
    }
   }
  }
 }
 if let Some(target)=delivery_url(app,row,inline).await?{
  sqlx::query("UPDATE pan_objects SET last_access_at=NOW() WHERE object_id=? AND (last_access_at IS NULL OR last_access_at<DATE_SUB(NOW(),INTERVAL 1 MINUTE))").bind(row.object_id).execute(&app.pool).await?;
  let mut response=Redirect::temporary(&target).into_response();
  response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("private, no-store"));
  response.headers_mut().insert(header::REFERRER_POLICY,HeaderValue::from_static("no-referrer"));
  return Ok(crate::pan_statistics::content(response,row,inline))
 }
 let response=serve_content_inner(app,row,headers,head,inline).await?;
 Ok(crate::pan_statistics::content(response,row,inline))
}
// Signed administrator review stays on the authenticated origin. Never hand
// the review capability to the public delivery redirect path.
pub(crate) async fn serve_review_content(app:&App,row:&FileAccess,headers:&HeaderMap,head:bool)->Result<Response>{
 serve_content_inner(app,row,headers,head,true).await
}
async fn serve_content_inner(app:&App,row:&FileAccess,headers:&HeaderMap,head:bool,inline:bool)->Result<Response>{
 pan_files::ensure_content_allowed(row)?;if row.deleted_at.is_some(){return Err(AppError(StatusCode::GONE,"文件已删除".into()))}
 sqlx::query("UPDATE pan_objects SET last_access_at=NOW() WHERE object_id=? AND (last_access_at IS NULL OR last_access_at<DATE_SUB(NOW(),INTERVAL 1 MINUTE))").bind(row.object_id).execute(&app.pool).await?;
 let p=pool(app,&row.storage_pool).await?;
 if p.driver=="local"{return pan_files::serve_local_content(row,headers,head,inline).await}
 if p.driver=="legacy_local"{let o=object(app,row.object_id).await?;if p.read_only!=1||o.read_only!=1{return Err(unavailable())}return pan_files::serve_opened_content(row,legacy::open(&row.object_path).await?,headers,head,inline).await}
 let etag=pan_files::content_etag(row);let range=if headers.get(header::IF_RANGE).is_none_or(|v|!etag.starts_with("W/")&&v.to_str().ok()==Some(&etag)){headers.get(header::RANGE).and_then(|v|v.to_str().ok())}else{None};
 let (start,len,partial)=match parse_range(range,row.byte_size as u64){Ok(v)=>v,Err(_)=>{let mut r=StatusCode::RANGE_NOT_SATISFIABLE.into_response();r.headers_mut().insert(header::CONTENT_RANGE,HeaderValue::from_str(&format!("bytes */{}",row.byte_size)).unwrap());return Ok(r)}};
 let mut cached_body=None;let mut cache_status="BYPASS";
 let (remote,parallel_quark)=if p.driver=="quark"{
  let q=quark::config(app,&p).await?;q.validate_key(&row.object_path)?;
  let identity=serde_json::to_string(&(row.object_id,&p.pool_key,p.config_ref,&row.object_path,row.byte_size,&row.sha256,&row.md5)).map_err(|_|unavailable())?;
  if let Some(cache)=download_cache::begin(&identity).await{
   let warm=cache.complete_range(start,len,row.byte_size as u64);cache_status=if warm{"HIT"}else{"MISS"};
   if head||len==0{if !warm{q.verify(&row.object_path,row.byte_size).await?}cached_body=Some(Body::empty());}
   else if let Some(bytes)=cache.small_cached_range(start,len,row.byte_size as u64).await{cached_body=Some(Body::from(bytes));}
   else{
    let mut stream=Box::pin(cache.chunks(q,row.object_path.clone(),start,len,row.byte_size as u64));
    // Resolve the first block before sending headers so origin failures retain 503 semantics.
    let first=stream.next().await.transpose()?.ok_or_else(unavailable)?;
    cached_body=Some(Body::from_stream(futures_util::stream::once(async move{Ok(first)}).chain(stream).map(|chunk:Result<axum::body::Bytes>|chunk.map_err(|_|std::io::Error::other("cached remote range failed")))));
   }
   (None,None)
  }else{
  q.verify(&row.object_path,row.byte_size).await?;
  if quark::is_striped(&row.object_path){(None,Some(q))}
  else{(Some(q.read(&row.object_path,head,if partial&&!head{Some((start,start+len-1))}else{None}).await?),None)}}
 }else{let s=s3_config(app,&p).await?;let mut request=s.request(if head{Method::HEAD}else{Method::GET},&row.object_path,&[],&hex::encode(Sha256::digest([])))?;if partial&&!head{request=request.header(header::RANGE,format!("bytes={}-{}",start,start+len-1));}(Some(request.send().await.map_err(|_|unavailable())?),None)};
 // HEAD uses object HEAD then the same locally calculated range semantics as local files.
 let expected_status=if partial&&!head{StatusCode::PARTIAL_CONTENT}else{StatusCode::OK};
 if let Some(ref remote)=remote{
  if remote.status()!=expected_status||p.driver!="quark"&&declared_length(remote)!=Some(if head{row.byte_size as u64}else{len}){return Err(unavailable())}
  if p.driver=="quark"&&declared_length(remote).is_some_and(|actual|actual!=if head{row.byte_size as u64}else{len}){return Err(unavailable())}
  if partial&&!head&&(p.driver!="quark"||remote.headers().contains_key(header::CONTENT_RANGE))&&remote.headers().get(header::CONTENT_RANGE).and_then(|h|h.to_str().ok())!=Some(format!("bytes {}-{}/{}",start,start+len-1,row.byte_size).as_str()){return Err(unavailable())}
 }
 let body=if let Some(body)=cached_body{body}else if head{Body::empty()}else if let Some(q)=parallel_quark{
  Body::from_stream(q.parallel_chunks(&row.object_path,start,len,row.byte_size as u64).map(|chunk|chunk.map_err(|_|std::io::Error::other("parallel remote range failed"))))
 }else{Body::from_stream(futures_util::stream::try_unfold((remote.ok_or_else(unavailable)?,0u64),move |(mut remote,total)|async move{
  match remote.chunk().await{
   Ok(Some(bytes))=>{let next=total.saturating_add(bytes.len()as u64);if next>len{return Err(std::io::Error::other("remote length mismatch"))}Ok(Some((bytes,(remote,next))))},
   Ok(None)if total==len=>Ok(None),
   Ok(None)=>Err(std::io::Error::other("remote stream ended early")),
   Err(_)=>Err(std::io::Error::other("remote stream failed")),
  }
 }))};
 let mut r=Response::new(body);*r.status_mut()=if partial{StatusCode::PARTIAL_CONTENT}else{StatusCode::OK};let h=r.headers_mut();
 h.insert(header::CONTENT_LENGTH,HeaderValue::from_str(&len.to_string()).unwrap());h.insert(header::ACCEPT_RANGES,HeaderValue::from_static("bytes"));h.insert(header::ETAG,HeaderValue::from_str(&etag).unwrap());
 h.insert(header::CACHE_CONTROL,HeaderValue::from_static("private, no-store"));h.insert(header::X_CONTENT_TYPE_OPTIONS,HeaderValue::from_static("nosniff"));h.insert("x-robots-tag",HeaderValue::from_static("noindex, nofollow, noarchive"));h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static(pan_files::content_csp(inline,&row.extension)));
 if p.driver=="quark"{h.insert("x-rustpan-download-cache",HeaderValue::from_static(cache_status));}
 h.insert(header::CONTENT_TYPE,HeaderValue::from_static(if inline{pan_files::safe_media_type(&row.extension)}else{"application/octet-stream"}));
 let name=percent_encoding::utf8_percent_encode(&row.name,percent_encoding::NON_ALPHANUMERIC);h.insert(header::CONTENT_DISPOSITION,HeaderValue::from_str(&format!("{}; filename=\"download\"; filename*=UTF-8''{}",if inline{"inline"}else{"attachment"},name)).unwrap());
 if partial{h.insert(header::CONTENT_RANGE,HeaderValue::from_str(&format!("bytes {}-{}/{}",start,start+len-1,row.byte_size)).unwrap());}Ok(r)
}
fn parse_range(value:Option<&str>,size:u64)->std::result::Result<(u64,u64,bool),()>{
 let Some(v)=value else{return Ok((0,size,false))};let v=v.strip_prefix("bytes=").ok_or(())?;if v.contains(',')||size==0{return Err(())}let(a,b)=v.split_once('-').ok_or(())?;
 if a.is_empty(){let n=b.parse::<u64>().map_err(|_|())?;if n==0{return Err(())}return Ok((size-n.min(size),n.min(size),true))}
 let a=a.parse::<u64>().map_err(|_|())?;let b=if b.is_empty(){size-1}else{b.parse::<u64>().map_err(|_|())?.min(size-1)};if a>=size||b<a{return Err(())}Ok((a,b-a+1,true))
}

pub async fn tombstone(app:&App,id_or_sha:&str)->Result<Option<Value>>{
 if ![32,64].contains(&id_or_sha.len())||!id_or_sha.bytes().all(|b|b.is_ascii_hexdigit()){return Ok(None)}
 let row=db::one(&app.pool,"SELECT file_id,name,byte_size,visibility,reason,cleaned_at FROM pan_storage_tombstone WHERE (file_id=? OR sha256=? OR md5=?) AND visibility IN ('public','hidden') ORDER BY cleaned_at DESC LIMIT 1",&[json!(id_or_sha),json!(id_or_sha),json!(id_or_sha)]).await?;
 Ok(if row.is_null(){None}else{Some(row)})
}
#[derive(FromRow)]
struct ActivityRow{object_id:i64,storage_pool:String,byte_size:i64,score:i64,last_activity:NaiveDateTime}

async fn activity_rows(app:&App,requested:&[i64])->Result<Vec<ActivityRow>>{
 let mut query=QueryBuilder::<MySql>::new("SELECT o.object_id,o.storage_pool,o.byte_size,CAST(COALESCE(SUM(d.full_downloads*8+d.previews*3+d.requests),0) AS SIGNED) score,COALESCE(o.last_access_at,o.created_at) last_activity FROM pan_objects o LEFT JOIN pan_files f ON f.object_id=o.object_id AND f.deleted_at IS NULL LEFT JOIN pan_access_daily d ON d.file_id=f.file_id AND d.day>=DATE_SUB(UTC_DATE(),INTERVAL 30 DAY) WHERE o.storage_state='ready' AND o.ref_count>0 AND (o.storage_pool='free_local'");
 if !requested.is_empty(){
  query.push(" OR o.object_id IN (");let mut ids=query.separated(",");for id in requested{ids.push_bind(*id);}ids.push_unseparated(")");
 }
 query.push(") GROUP BY o.object_id,o.storage_pool,o.byte_size,o.last_access_at,o.created_at ORDER BY score DESC,last_activity DESC,o.object_id DESC");
 query.build_query_as().fetch_all(&app.pool).await.map_err(Into::into)
}

async fn public_pool_overview_from_rows(app:&App,rows:&[ActivityRow])->Result<Value>{
 let p=pool(app,"free_local").await?;
 let used=rows.iter().filter(|r|r.storage_pool=="free_local").fold(0_i64,|sum,r|sum.saturating_add(r.byte_size));
 Ok(json!({"poolKey":p.pool_key,"name":p.name,"capacityBytes":0,"usedBytes":used,
  "cleanupEnabled":false,"estimatedCleanupAt":null,"policy":""}))
}

pub async fn public_pool_overview(app:&App)->Result<Value>{
 let rows=activity_rows(app,&[]).await?;
 public_pool_overview_from_rows(app,&rows).await
}

pub async fn lifecycle_profiles(app:&App,requested:&[i64])->Result<HashMap<i64,Value>>{
 if requested.is_empty(){return Ok(HashMap::new())}
 Ok(lifecycle_profiles_with_pool(app,requested).await?.0)
}

pub async fn lifecycle_profiles_with_pool(app:&App,requested:&[i64])->Result<(HashMap<i64,Value>,Value)>{
 let mut result=HashMap::new();
 if !requested.is_empty(){
  let mut query=QueryBuilder::<MySql>::new("SELECT o.object_id,o.storage_pool,p.driver,p.paid_only FROM pan_objects o JOIN pan_storage_pool p ON p.pool_key=o.storage_pool WHERE o.object_id IN (");
  let mut ids=query.separated(",");for id in requested{ids.push_bind(*id);}ids.push_unseparated(")");
  let rows:Vec<(i64,String,String,i8)>=query.build_query_as().fetch_all(&app.pool).await?;
  for (id,key,driver,paid) in rows{let fast=driver!="quark"&&paid==1;
   result.insert(id,json!({"poolKey":key,"speedClass":if fast{"high_speed"}else{"standard"},"temporary":false,"activityClass":"long_term","deletionHint":"","estimatedDeletionAt":Value::Null}));
  }
 }
 Ok((result,json!({"capacityBytes":0,"usedBytes":0,"cleanupEnabled":false,"policy":""})))
}
async fn cleanup_free_pool(app:&App,p:&Pool,incoming:i64,proactive:bool)->Result<()>{
 if p.pool_key=="free_local"||p.paid_only!=0||p.read_only!=0||p.cleanup_enabled!=1||p.capacity_bytes==0{return Ok(())}
 let token=auth::random_hex(32);
 let claimed=sqlx::query("UPDATE pan_storage_lock SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 15 MINUTE) WHERE lock_name='cleanup' AND (lease_until IS NULL OR lease_until<NOW())").bind(&token).execute(&app.pool).await?.rows_affected();
 if claimed==0{return Err(busy())}
 let result=async{
  let used:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_objects WHERE storage_pool='free_local'").fetch_one(&app.pool).await?;
  if !proactive&&used.saturating_add(incoming)<=p.capacity_bytes{return Ok(())}
  // Never perform destructive work when the incoming object cannot fit even in an empty pool.
  if incoming>p.capacity_bytes{return Err(AppError(StatusCode::INSUFFICIENT_STORAGE,"文件大于免费池总容量".into()))}
  let target_base=p.capacity_bytes.saturating_mul(p.target_percent as i64)/100;
  let target=if proactive{target_base}else{target_base.saturating_sub(incoming).max(0)};
  // Files below the 50 GiB activity boundary are reclaimed first. Activity is
  // based on the same 30-day download/preview/request score shown to users.
  let candidates:Vec<String>=sqlx::query_scalar("SELECT f.file_id FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id LEFT JOIN pan_paid_file_migration pm ON pm.file_id=f.file_id AND pm.target_pool<>'free_local' AND pm.status IN('pending','processing','failed') WHERE o.storage_pool='free_local' AND o.read_only=0 AND o.storage_state='ready' AND f.deleted_at IS NULL AND pm.file_id IS NULL AND f.created_at>='2025-06-01 00:00:00' AND (o.lease_until IS NULL OR o.lease_until<NOW()) ORDER BY COALESCE((SELECT SUM(d.full_downloads*8+d.previews*3+d.requests) FROM pan_access_daily d JOIN pan_files af ON af.file_id=d.file_id WHERE af.object_id=o.object_id AND d.day>=DATE_SUB(UTC_DATE(),INTERVAL 30 DAY)),0),COALESCE(o.last_access_at,o.created_at),f.file_id LIMIT 5000")
   .fetch_all(&app.pool).await?;
  for id in candidates{
   let used:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_objects WHERE storage_pool='free_local'").fetch_one(&app.pool).await?;if used<=target{break}
   // Quota -> logical file -> object is the same ordering as file deletion.
   let principal:Option<String>=sqlx::query_scalar("SELECT principal FROM pan_files WHERE file_id=?").bind(&id).fetch_optional(&app.pool).await?;let Some(principal)=principal else{continue};
   let mut tx=app.pool.begin().await?;sqlx::query("SELECT principal FROM pan_user_storage WHERE principal=? FOR UPDATE").bind(&principal).fetch_optional(&mut *tx).await?;
   let f=sqlx::query("SELECT file_id,object_id,user_id,name,visibility,byte_size,deleted_at FROM pan_files WHERE file_id=? FOR UPDATE").bind(&id).fetch_optional(&mut *tx).await?;let Some(f)=f else{continue};if f.try_get::<Option<NaiveDateTime>,_>("deleted_at")?.is_some(){continue}
   let protected:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_paid_file_migration WHERE file_id=? AND target_pool<>'free_local' AND status IN('pending','processing','failed')").bind(&id).fetch_one(&mut *tx).await?;if protected>0{continue}
   let object_id:i64=f.try_get("object_id")?;let o:Object=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=? FOR UPDATE")).bind(object_id).fetch_one(&mut *tx).await?;
   if o.storage_pool!="free_local"||o.read_only!=0||o.storage_state!="ready"||o.lease_until.is_some_and(|t|t>Utc::now().naive_utc()){continue}
   sqlx::query("UPDATE pan_files SET deleted_at=NOW(),deletion_reason='free_pool_capacity' WHERE file_id=?").bind(&id).execute(&mut *tx).await?;
   sqlx::query("INSERT INTO pan_storage_tombstone(file_id,sha256,md5,user_id,name,visibility,byte_size) VALUES(?,?,?,?,?,?,?)")
    .bind(&id).bind(&o.sha256).bind(&o.md5).bind(f.try_get::<Option<i64>,_>("user_id")?).bind(f.try_get::<String,_>("name")?).bind(f.try_get::<String,_>("visibility")?).bind(o.byte_size).execute(&mut *tx).await?;
   sqlx::query("INSERT INTO pan_storage_cleanup_log(object_id,file_id,pool_key,action,byte_size,detail) VALUES(?,?,'free_local','capacity_tombstone',?,'system cleanup; recycle-bin references retained')").bind(object_id).bind(&id).bind(o.byte_size).execute(&mut *tx).await?;
   sqlx::query("DELETE FROM pan_files WHERE file_id=?").bind(&id).execute(&mut *tx).await?;
   sqlx::query("UPDATE pan_objects SET ref_count=GREATEST(0,ref_count-1),updated_at=NOW() WHERE object_id=?").bind(object_id).execute(&mut *tx).await?;
   sqlx::query("UPDATE pan_user_storage SET used_bytes=GREATEST(0,used_bytes-?) WHERE principal=?").bind(o.byte_size).bind(&principal).execute(&mut *tx).await?;
   tx.commit().await?;let _=collect_object(app,object_id,true).await;
  }
  let remaining:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_objects WHERE storage_pool='free_local'").fetch_one(&app.pool).await?;
  if remaining>target{return Err(AppError(StatusCode::INSUFFICIENT_STORAGE,"公益池待清理文件过多，本轮已清理一批，请重试上传".into()))}
  Ok(())
 }.await;
 sqlx::query("UPDATE pan_storage_lock SET lease_token=NULL,lease_until=NULL WHERE lock_name='cleanup' AND lease_token=?").bind(&token).execute(&app.pool).await?;result
}

/// Keep the public-benefit pool away from its hard ceiling. At 90% usage the
/// least-active, unprotected files are reclaimed back to the configured target.
/// Paid files and paid-upgrade migrations are excluded by the cleanup query.
async fn maintain_free_pool(app:&App)->Result<()> {
 let p=pool(app,"free_local").await?;
 if p.capacity_bytes<=0||p.cleanup_enabled!=1{return Ok(())}
 let used:i64=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(byte_size),0) AS SIGNED) FROM pan_objects WHERE storage_pool='free_local'").fetch_one(&app.pool).await?;
 if used<p.capacity_bytes.saturating_mul(90)/100{return Ok(())}
 cleanup_free_pool(app,&p,0,true).await
}
async fn delete_entity(app:&App,p:&Pool,o:&Object)->Result<()>{
 if p.read_only!=0||o.read_only!=0||p.driver.starts_with("legacy_"){return Err(AppError::forbidden())}
 if p.driver=="local"{
  if !o.object_path.starts_with(&format!("objects/{}/",p.pool_key)){return Err(AppError::forbidden())}
  let local=path(&o.object_path)?;let writing=local.with_extension("writing");
  match fs::remove_file(&writing).await{Ok(())=>(),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),Err(e)=>return Err(io_error(e))}
  match fs::remove_file(local).await{Ok(())=>(),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),Err(e)=>return Err(io_error(e))}
 }else if p.driver=="quark"{quark::config(app,p).await?.delete(&o.object_path).await?}
 else{let s=s3_config(app,p).await?;if s.read_only||!o.object_path.starts_with(&s.prefix){return Err(AppError::forbidden())}let r=s.empty(Method::DELETE,&o.object_path,&[]).await?;if !r.status().is_success()&&r.status()!=StatusCode::NOT_FOUND{return Err(unavailable())}}
 Ok(())
}
async fn collect_object(app:&App,id:i64,immediate:bool)->Result<bool>{
 let token=auth::random_hex(32);let mut tx=app.pool.begin().await?;
 let row:Option<Object>=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=? FOR UPDATE")).bind(id).fetch_optional(&mut *tx).await?;let Some(o)=row else{return Ok(false)};
 if o.read_only!=0||o.lease_until.is_some_and(|t|t>Utc::now().naive_utc()){return Ok(false)}
 if !immediate{let old:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_objects WHERE object_id=? AND updated_at<DATE_SUB(NOW(),INTERVAL 15 MINUTE)").bind(id).fetch_one(&mut *tx).await?;if old==0{return Ok(false)}}
 let refs:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_files WHERE object_id=?").bind(id).fetch_one(&mut *tx).await?;
 if refs!=0{if o.ref_count!=refs{sqlx::query("UPDATE pan_objects SET ref_count=? WHERE object_id=?").bind(refs).bind(id).execute(&mut *tx).await?;tx.commit().await?;}return Ok(false)}
 let p=pool(app,&o.storage_pool).await?;if p.read_only!=0{return Ok(false)}
 sqlx::query("UPDATE pan_objects SET ref_count=0,storage_state='deleting',lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL ? SECOND) WHERE object_id=?").bind(&token).bind(LEASE_SECONDS).bind(id).execute(&mut *tx).await?;tx.commit().await?;
 if let Err(e)=delete_entity(app,&p,&o).await{let _=release_object(app,id,&token).await;return Err(e)}
 let mut tx=app.pool.begin().await?;sqlx::query("SELECT object_id FROM pan_objects WHERE object_id=? AND lease_token=? FOR UPDATE").bind(id).bind(&token).fetch_one(&mut *tx).await?;
 sqlx::query("INSERT INTO pan_storage_cleanup_log(object_id,pool_key,action,byte_size) VALUES(?,?,'object_deleted',?)").bind(id).bind(&o.storage_pool).bind(o.byte_size).execute(&mut *tx).await?;
 sqlx::query("DELETE FROM pan_objects WHERE object_id=? AND lease_token=? AND ref_count=0").bind(id).bind(&token).execute(&mut *tx).await?;tx.commit().await?;Ok(true)
}
/// Called by the file session cleanup worker. Includes user recycle-bin references.
pub async fn gc_once(app:&App)->Result<i64>{
 let ids:Vec<i64>=sqlx::query_scalar("SELECT object_id FROM pan_objects WHERE ref_count=0 AND read_only=0 AND updated_at<DATE_SUB(NOW(),INTERVAL 15 MINUTE) AND (lease_until IS NULL OR lease_until<NOW()) ORDER BY object_id LIMIT 100").fetch_all(&app.pool).await?;
 let mut removed=0;for id in ids{match collect_object(app,id,false).await{Ok(true)=>removed+=1,Ok(false)=>(),Err(_)=>tracing::warn!(object_id=id,"storage GC deferred")}}
 let cache:Vec<(String,String)>=sqlx::query_as("SELECT cache_id,cache_path FROM pan_storage_cache WHERE expires_at<NOW() LIMIT 100").fetch_all(&app.pool).await?;
 for(id,_relative)in cache{
  let mut tx=app.pool.begin().await?;let expired:Option<String>=sqlx::query_scalar("SELECT cache_path FROM pan_storage_cache WHERE cache_id=? AND expires_at<NOW() FOR UPDATE").bind(&id).fetch_optional(&mut *tx).await?;
  let Some(relative)=expired else{continue};
  match fs::remove_file(path(&relative)?).await{Ok(())=>(),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),Err(_)=>continue}
  sqlx::query("DELETE FROM pan_storage_cache WHERE cache_id=?").bind(id).execute(&mut *tx).await?;tx.commit().await?;
 }
 let rows:Vec<(i64,String,String,String)>=sqlx::query_as("SELECT multipart_id,pool_key,object_path,upload_id FROM pan_storage_multipart WHERE expires_at<NOW() LIMIT 20").fetch_all(&app.pool).await?;
 for(id,key,object,upload)in rows{let action=async{let p=pool(app,&key).await?;if p.read_only!=0{return Err(AppError::forbidden())}let s=s3_config(app,&p).await?;if s.read_only||!object.starts_with(&s.prefix){return Err(AppError::forbidden())}let r=s.empty(Method::DELETE,&object,&[("uploadId",upload)]).await?;if !r.status().is_success()&&r.status()!=StatusCode::NOT_FOUND{return Err(unavailable())}sqlx::query("DELETE FROM pan_storage_multipart WHERE multipart_id=?").bind(id).execute(&app.pool).await?;Ok(())}.await;if action.is_err(){tracing::warn!(multipart_id=id,"multipart cleanup deferred")}}
 sqlx::query("DELETE FROM pan_storage_cleanup_log WHERE created_at<DATE_SUB(NOW(),INTERVAL 90 DAY) LIMIT 500").execute(&app.pool).await?;Ok(removed)
}

#[path="pan_storage_campaign.rs"] mod campaign;
async fn queue_migration(app:&App,a:&auth::Actor,input:&Input)->Result<Value>{
 a.require("pan:storage:migrate")?;
 let key=input.s("targetPool");let target=pool(app,&key).await?;if target.enabled!=1||target.read_only!=0{return Err(AppError::bad("目标池不可写"))}
 let mut ids:Vec<i64>=input.body["objectIds"].as_array().ok_or_else(||AppError::bad("请选择对象"))?.iter().map(db::num).collect();ids.sort_unstable();ids.dedup();
 if ids.is_empty()||ids.len()>300||ids.iter().any(|id|*id<1){return Err(AppError::bad("每批选择1–300个对象"))}
 let mut tx=app.pool.begin().await?;sqlx::query("SELECT lock_name FROM pan_storage_lock WHERE lock_name='migration_queue' FOR UPDATE").fetch_one(&mut *tx).await?;
 let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_storage_migration WHERE status IN ('pending','processing')").fetch_one(&mut *tx).await?;
 if count+ids.len()as i64>500{return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"迁移队列上限500，请稍后重试".into()))}
 let mut added=Vec::new();let mut skipped=Vec::new();
 for id in ids{
  let o:Option<Object>=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=?")).bind(id).fetch_optional(&mut *tx).await?;
  let Some(o)=o else{skipped.push(json!({"objectId":id,"reason":"missing"}));continue};
  if o.storage_pool==key||o.storage_state!="ready"||o.ref_count<1{skipped.push(json!({"objectId":id,"reason":"same_pool_or_unavailable"}));continue}
  if target.driver=="quark" {let blocked:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_files WHERE object_id=? AND (security_status IS NULL OR security_status NOT IN('normal','approved'))").bind(id).fetch_one(&mut *tx).await?;if blocked>0{skipped.push(json!({"objectId":id,"reason":"moderation_not_approved"}));continue}}
  // A private or historical pool can never be demoted into the reclaimable public pool.
  let source=pool(app,&o.storage_pool).await?;if target.paid_only==0&&(source.paid_only==1||o.read_only==1)&&!(target.pool_key=="free_local"&&source.archive_downloads>0){skipped.push(json!({"objectId":id,"reason":"protected_pool"}));continue}
  let result=sqlx::query("INSERT INTO pan_storage_migration(object_id,target_pool,created_by,source_bytes) VALUES(?,?,?,?) ON DUPLICATE KEY UPDATE migration_id=LAST_INSERT_ID(migration_id)").bind(id).bind(&key).bind(a.id()).bind(o.byte_size).execute(&mut *tx).await?;
  added.push(json!({"objectId":id,"migrationId":result.last_insert_id()}));
 }tx.commit().await?;Ok(json!({"queued":added,"skipped":skipped,"queueLimit":500}))
}
async fn migrate_one(app:&App,id:i64,source_id:i64,target_key:&str)->Result<()> {
 let token=auth::random_hex(32);let claimed=sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL ? SECOND) WHERE object_id=? AND storage_state='ready' AND (lease_until IS NULL OR lease_until<NOW())")
  .bind(&token).bind(LEASE_SECONDS).bind(source_id).execute(&app.pool).await?.rows_affected();if claimed==0{return Err(busy())}
 let source=object(app,source_id).await?;
  let source_guard=PreparedObject{object_id:source_id,lease_token:token.clone(),app:app.clone()};
 let p=pool(app,target_key).await?;let from=pool(app,&source.storage_pool).await?;
 if p.driver=="quark" {let blocked:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_files WHERE object_id=? AND (security_status IS NULL OR security_status NOT IN('normal','approved'))").bind(source_id).fetch_one(&app.pool).await?;if blocked>0{return Err(AppError::bad("文件尚未通过审核，暂不迁往夸克"))}}
 if p.paid_only==0&&(from.paid_only==1||source.read_only!=0)&&!(p.pool_key=="free_local"&&from.archive_downloads>0){return Err(AppError::forbidden())}
 let row=FileAccess{file_id:String::new(),user_id:None,principal:String::new(),object_id:source.object_id,name:String::new(),extension:String::new(),byte_size:source.byte_size,visibility:"private".into(),security_status:"pending".into(),sha256:source.sha256.clone(),md5:source.md5.clone(),storage_pool:source.storage_pool.clone(),upload_ip:None,upload_ip_location:String::new(),object_path:source.object_path.clone(),deleted_at:None,created_at:Utc::now().naive_utc(),updated_at:Utc::now().naive_utc()};
 let local=materialize(app,&row,OBJECT_LIMIT).await?;
 let owner:Option<i64>=sqlx::query_scalar("SELECT MIN(user_id) FROM pan_files WHERE object_id=? AND user_id IS NOT NULL").bind(source_id).fetch_one(&app.pool).await?;
 let prepared=prepare_in_pool(app,&p,owner,&local.path,&local.sha256,&source.md5,source.byte_size).await?;
 // Independent target GET/hash verification completed above. Lock both object versions before
 // switching every logical reference, including the user's recycle bin, in one transaction.
 let mut tx=app.pool.begin().await?;
 let current:Object=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=? FOR UPDATE")).bind(source_id).fetch_one(&mut *tx).await?;
 if current.object_version!=source.object_version||current.lease_token.as_deref()!=Some(&token)||!current.lease_until.is_some_and(|t|t>Utc::now().naive_utc()){return Err(busy())}
 if matches!(target_key,"quark_free"|"free_local"){let paid:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_files f JOIN pan_membership m ON m.user_id=f.user_id WHERE f.object_id=? AND m.status='active' AND m.paid=1 AND m.starts_at<=NOW() AND (m.expires_at IS NULL OR m.expires_at>NOW())").bind(source_id).fetch_one(&mut *tx).await?;if paid>0{return Err(AppError::bad("付费引用受保护，取消普通存储迁移"))}}
 if p.archive_downloads>0{let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_files WHERE object_id=? AND deleted_at IS NULL").bind(source_id).fetch_one(&mut *tx).await?;let restricted:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_files f LEFT JOIN pan_file_access a ON a.file_id=f.file_id WHERE f.object_id=? AND f.deleted_at IS NULL AND (f.visibility<>'public' OR f.security_status NOT IN('normal','approved') OR a.password_hash IS NOT NULL OR COALESCE(a.price_cents,0)>0)").bind(source_id).fetch_one(&mut *tx).await?;if active<1||restricted>0{return Err(AppError::forbidden())}}
 if p.driver=="quark" {let states:Vec<String>=sqlx::query_scalar("SELECT security_status FROM pan_files WHERE object_id=? FOR UPDATE").bind(source_id).fetch_all(&mut *tx).await?;if states.iter().any(|state|!matches!(state.as_str(),"normal"|"approved")){return Err(AppError::bad("审核状态已变化，保留本地文件"))}}
 let target_id=prepared.lock_for_reference(&mut tx).await?;
 let moved=sqlx::query("UPDATE pan_files SET object_id=?,updated_at=NOW() WHERE object_id=?").bind(target_id).bind(source_id).execute(&mut *tx).await?.rows_affected()as i64;
 sqlx::query("UPDATE pan_objects SET ref_count=(SELECT COUNT(*) FROM pan_files WHERE object_id=?),object_version=object_version+1,updated_at=NOW() WHERE object_id=?").bind(target_id).bind(target_id).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_objects SET ref_count=0,object_version=object_version+1,updated_at=NOW() WHERE object_id=?").bind(source_id).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_storage_migration SET target_object_id=?,status='completed',lease_until=NULL,verified_sha256=?,moved_references=?,last_error='' WHERE migration_id=? AND status='processing'").bind(target_id).bind(&local.sha256).bind(moved).bind(id).execute(&mut *tx).await?;
 sqlx::query("INSERT INTO pan_storage_cleanup_log(object_id,pool_key,action,byte_size,detail) VALUES(?,?,'migration_verified',?,'all references switched; source retained for delayed GC')").bind(source_id).bind(target_key).bind(source.byte_size).execute(&mut *tx).await?;
 tx.commit().await?;prepared.release().await?;source_guard.release().await?;
 // Once an archived object becomes restricted, remove its now-unreferenced public copy
 // immediately. A failed deletion remains eligible for the normal delayed GC retry.
 if from.archive_downloads>0&&p.pool_key=="free_local"{if let Err(error)=collect_object(app,source_id,true).await{tracing::warn!(object_id=source_id,message=%error.1,"archived source cleanup deferred")}}
 Ok(())
}
async fn complete_paid_migration(app:&App,id:i64,target:Option<i64>)->Result<()>{
 sqlx::query("UPDATE pan_paid_file_migration SET target_object_id=?,status='completed',lease_until=NULL,last_error='',completed_at=NOW() WHERE migration_id=? AND status='processing'").bind(target).bind(id).execute(&app.pool).await?;Ok(())
}
async fn cancel_paid_migration(app:&App,id:i64)->Result<()>{sqlx::query("UPDATE pan_paid_file_migration SET status='cancelled',lease_until=NULL,last_error='会员已续期，取消普通存储迁移' WHERE migration_id=? AND status IN('pending','processing','failed')").bind(id).execute(&app.pool).await?;Ok(())}
/// Move one paid customer's logical file, rather than every reference to the
/// deduplicated source object. The queue row itself is the cleanup protection.
async fn migrate_paid_file(app:&App,id:i64,file_id:&str,uid:i64,target_key:&str)->Result<()> {
 let row:Option<FileAccess>=sqlx::query_as("SELECT f.file_id,f.user_id,f.principal,f.object_id,f.name,f.extension,f.byte_size,f.visibility,f.security_status,o.sha256,o.md5,o.storage_pool,f.upload_ip,f.upload_ip_location,o.object_path,f.deleted_at,f.created_at,f.updated_at FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=? AND f.user_id=?")
  .bind(file_id).bind(uid).fetch_optional(&app.pool).await?;
 let Some(row)=row else{return complete_paid_migration(app,id,None).await};
 if row.deleted_at.is_some()||row.storage_pool==target_key{return complete_paid_migration(app,id,Some(row.object_id)).await}
 let target=pool(app,target_key).await?;
 let source_pool=pool(app,&row.storage_pool).await?;let downgrade=matches!(target_key,"quark_free"|"free_local");
 if target.enabled!=1||target.read_only!=0||if downgrade{target.paid_only!=0||source_pool.paid_only!=1}else{target.paid_only!=1}{return Err(unavailable())}
 if downgrade{let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_membership WHERE user_id=? AND status='active' AND paid=1 AND (expires_at IS NULL OR expires_at>NOW())").bind(uid).fetch_one(&app.pool).await?;if active>0{return cancel_paid_migration(app,id).await}}
 if target.driver=="quark"&&!matches!(row.security_status.as_str(),"normal"|"approved"){return Err(AppError::bad("文件尚未通过审核，源文件保留"))}
 let token=auth::random_hex(32);
 let claimed=sqlx::query("UPDATE pan_objects SET lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL ? SECOND) WHERE object_id=? AND storage_pool=? AND storage_state='ready' AND (lease_until IS NULL OR lease_until<NOW())")
  .bind(&token).bind(LEASE_SECONDS).bind(row.object_id).bind(&row.storage_pool).execute(&app.pool).await?.rows_affected();
 if claimed==0{return Err(busy())}
 let source_guard=PreparedObject{object_id:row.object_id,lease_token:token.clone(),app:app.clone()};
 let source=object(app,row.object_id).await?;
 let sha=source.sha256.as_deref().filter(|v|valid_sha(v)).ok_or_else(||AppError::bad("源文件尚无已验证SHA256"))?;
 let local=materialize(app,&row,OBJECT_LIMIT).await?;
 let prepared=prepare_in_pool(app,&target,Some(uid),&local.path,sha,&source.md5,source.byte_size).await?;
 // Use the same quota -> logical file -> object lock order as deletion. Storage
 // accounting is unchanged because only the physical pool is being upgraded.
 let mut tx=app.pool.begin().await?;
 sqlx::query("SELECT principal FROM pan_user_storage WHERE user_id=? FOR UPDATE").bind(uid).fetch_optional(&mut *tx).await?;
 let current:Option<(i64,Option<i64>,Option<NaiveDateTime>,String)>=sqlx::query_as("SELECT object_id,user_id,deleted_at,security_status FROM pan_files WHERE file_id=? FOR UPDATE").bind(file_id).fetch_optional(&mut *tx).await?;
 let Some((current_object,current_user,deleted,current_security))=current else{drop(tx);return complete_paid_migration(app,id,None).await};
 if current_user!=Some(uid)||deleted.is_some(){drop(tx);return complete_paid_migration(app,id,None).await}
 if target.driver=="quark"&&!matches!(current_security.as_str(),"normal"|"approved"){return Err(AppError::bad("审核状态已变化，保留源文件"))}
 if current_object!=row.object_id{
  let current_pool:Option<String>=sqlx::query_scalar("SELECT storage_pool FROM pan_objects WHERE object_id=?").bind(current_object).fetch_optional(&mut *tx).await?;
  drop(tx);return if current_pool.as_deref()==Some(target_key){complete_paid_migration(app,id,Some(current_object)).await}else{Err(busy())}
 }
 if downgrade{let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_membership WHERE user_id=? AND status='active' AND paid=1 AND (expires_at IS NULL OR expires_at>NOW())").bind(uid).fetch_one(&mut *tx).await?;if active>0{sqlx::query("UPDATE pan_paid_file_migration SET status='cancelled',lease_until=NULL,last_error='会员已续期，取消普通存储迁移' WHERE migration_id=? AND status='processing'").bind(id).execute(&mut *tx).await?;tx.commit().await?;prepared.release().await?;source_guard.release().await?;return Ok(())}}
 if !downgrade{let valid:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_membership m JOIN pan_file_groups g ON g.group_id=m.group_id WHERE m.user_id=? AND m.status='active' AND m.paid=1 AND m.starts_at<=NOW() AND (m.expires_at IS NULL OR m.expires_at>NOW()) AND g.storage_pool=?").bind(uid).bind(target_key).fetch_one(&mut *tx).await?;if valid==0{drop(tx);return cancel_paid_migration(app,id).await}}
 let locked:Object=sqlx::query_as(&format!("{OBJECT_SQL} WHERE object_id=? FOR UPDATE")).bind(row.object_id).fetch_one(&mut *tx).await?;
 if locked.lease_token.as_deref()!=Some(&token)||!locked.lease_until.is_some_and(|v|v>Utc::now().naive_utc()){return Err(busy())}
 let target_id=prepared.lock_for_reference(&mut tx).await?;
 sqlx::query("UPDATE pan_files SET object_id=?,updated_at=NOW() WHERE file_id=? AND user_id=?").bind(target_id).bind(file_id).bind(uid).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_objects SET ref_count=(SELECT COUNT(*) FROM pan_files WHERE object_id=?),object_version=object_version+1,updated_at=NOW() WHERE object_id=?").bind(target_id).bind(target_id).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_objects SET ref_count=(SELECT COUNT(*) FROM pan_files WHERE object_id=?),object_version=object_version+1,updated_at=NOW() WHERE object_id=?").bind(row.object_id).bind(row.object_id).execute(&mut *tx).await?;
 sqlx::query("UPDATE pan_paid_file_migration SET target_object_id=?,status='completed',lease_until=NULL,last_error='',completed_at=NOW() WHERE migration_id=? AND status='processing'").bind(target_id).bind(id).execute(&mut *tx).await?;
 sqlx::query("INSERT INTO pan_storage_cleanup_log(object_id,file_id,pool_key,action,byte_size,detail) VALUES(?,?,?,?,?,?)").bind(row.object_id).bind(file_id).bind(target_key).bind(if downgrade{"membership_expired_to_public"}else{"paid_upgrade_migrated"}).bind(source.byte_size).bind(if downgrade{"membership expired; copied and verified into ordinary storage"}else{"paid purchase protected first; one logical reference migrated"}).execute(&mut *tx).await?;
 tx.commit().await?;prepared.release().await?;source_guard.release().await?;Ok(())
}
async fn paid_migration_tick(app:&App)->Result<()> {
 let mut tx=app.pool.begin().await?;
 let row:Option<(i64,String,i64,String,i32)>=sqlx::query_as("SELECT migration_id,CONVERT(file_id USING utf8mb4),CAST(user_id AS SIGNED),CONVERT(target_pool USING utf8mb4),attempts FROM pan_paid_file_migration m WHERE ((status='pending' AND available_at<=NOW()) OR (status='processing' AND lease_until<NOW())) AND NOT EXISTS(SELECT 1 FROM pan_files f CROSS JOIN pan_storage_pool p WHERE p.pool_key=m.target_pool AND f.file_id=m.file_id AND (f.security_status IN('pending','processing') OR (p.driver='quark' AND f.security_status NOT IN('normal','approved')))) ORDER BY migration_id LIMIT 1 FOR UPDATE").fetch_optional(&mut *tx).await?;
 let Some((id,file_id,uid,target,attempts))=row else{return Ok(())};
 if attempts>=5{sqlx::query("UPDATE pan_paid_file_migration SET status='failed',lease_until=NULL,last_error='自动迁移重试达到上限；文件继续受保护，需管理员重试' WHERE migration_id=?").bind(id).execute(&mut *tx).await?;tx.commit().await?;return Ok(())}
 sqlx::query("UPDATE pan_paid_file_migration SET status='processing',attempts=attempts+1,lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE) WHERE migration_id=?").bind(id).execute(&mut *tx).await?;tx.commit().await?;
 let result=tokio::time::timeout(Duration::from_secs(OP_SECONDS),migrate_paid_file(app,id,&file_id,uid,&target)).await;
 if !matches!(result,Ok(Ok(()))){sqlx::query("UPDATE pan_paid_file_migration SET status=?,lease_until=NULL,available_at=DATE_ADD(NOW(),INTERVAL ? SECOND),last_error='迁移未完成；源文件仍可用且继续受清理保护' WHERE migration_id=? AND status='processing'")
  .bind(if attempts>=4{"failed"}else{"pending"}).bind(30*(attempts+1)*(attempts+1)).bind(id).execute(&app.pool).await?;}Ok(())
}
async fn migration_tick(app:&App,large_first:bool)->Result<()> {
 let mut tx=app.pool.begin().await?;
 let order=if large_first{"(source_pool LIKE 'review_%') DESC,source_bytes DESC,migration_id"}else{"(source_pool LIKE 'review_%') DESC,source_bytes,migration_id"};
 // Both lanes claim under the same row lock, then release it before network IO.
 let row:Option<(i64,i64,String,i32)>=sqlx::query_as(&format!("SELECT m.migration_id,m.object_id,m.target_pool,m.attempts FROM pan_storage_migration m WHERE ((m.status='pending' AND m.available_at<=NOW()) OR (m.status='processing' AND m.lease_until<NOW())) AND (NOT EXISTS(SELECT 1 FROM pan_storage_pool p WHERE p.pool_key=m.target_pool AND p.driver='quark') OR NOT EXISTS(SELECT 1 FROM pan_files f WHERE f.object_id=m.object_id AND f.security_status NOT IN('normal','approved'))) ORDER BY {order} LIMIT 1 FOR UPDATE")).fetch_optional(&mut *tx).await?;
 let Some((id,object_id,key,attempts))=row else{return Ok(())};
 // Transient source, network and Quark failures keep retrying. The counter is
 // diagnostic only, so clamp it rather than turning a temporary outage into loss.
 sqlx::query("UPDATE pan_storage_migration SET status='processing',attempts=LEAST(attempts+1,1000000),lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE),last_error='' WHERE migration_id=?").bind(id).execute(&mut *tx).await?;tx.commit().await?;
 let direct:bool=sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM pan_objects o JOIN pan_storage_pool p ON p.pool_key=o.storage_pool JOIN pan_storage_pool t ON t.pool_key=? WHERE o.object_id=? AND p.driver IN('s3','legacy_s3') AND t.driver='quark'").bind(&key).bind(object_id).fetch_one(&app.pool).await?>0;
 let result=tokio::time::timeout(Duration::from_secs(if direct{campaign::MIGRATION_SECONDS}else{OP_SECONDS}),async{if direct{campaign::migrate(app,id,object_id,&key).await}else{migrate_one(app,id,object_id,&key).await}}).await;
 if !matches!(result,Ok(Ok(()))){let error=match &result{Ok(Err(e))=>e.1.chars().take(150).collect::<String>(),_=>"迁移超时，源引用保留".into()};let terminal=migration_terminal_error(&error);let delay=30i64*(1i64<<((attempts.max(1)as u32).saturating_sub(1).min(7)));
  sqlx::query("UPDATE pan_storage_migration SET status=?,lease_until=NULL,available_at=DATE_ADD(NOW(),INTERVAL ? SECOND),last_error=?,transfer_phase=? WHERE migration_id=? AND status='processing'")
   .bind(if terminal{"failed"}else{"pending"}).bind(if terminal{0}else{delay}).bind(&error).bind(if terminal{"blocked"}else{"retry_wait"}).bind(id).execute(&app.pool).await?;}Ok(())
}
fn migration_terminal_error(error:&str)->bool{
 ["夸克拒绝上传或需要人工确认","夸克池容量不足","源对象不可读取或大小已改变","源对象完整性校验不一致","目标对象完整性不一致","文件超过当前无缓存分片上限","夸克上传端点异常","R2 object identity, range or length changed","source digest mismatch","target already exists with different","已有分片目标未完成","迁移必须从R2到长期夸克池","无缓存迁移要求本机专用上传通道"].iter().any(|needle|error.contains(needle))
}
#[cfg(test)]mod migration_retry_tests{
 use super::*;
 #[test]fn only_explicit_nonrecoverable_errors_stop_retries(){
  assert!(!migration_terminal_error("存储服务暂不可用，请稍后重试"));
  assert!(!migration_terminal_error("迁移超时，源引用保留"));
  assert!(migration_terminal_error("夸克拒绝上传或需要人工确认；源文件已保留"));
  assert!(migration_terminal_error("源对象完整性校验不一致，源文件已保留"));
 }
}
async fn migrate_free_local_tick(app:&App)->Result<()>{
 sqlx::query("INSERT IGNORE INTO pan_storage_migration(object_id,target_pool,created_by,source_bytes,source_pool) SELECT o.object_id,m.target_pool,0,o.byte_size,o.storage_pool FROM pan_objects o JOIN pan_review_staging_pool m ON m.pool_key=o.storage_pool JOIN pan_storage_pool p ON p.pool_key=m.target_pool WHERE o.storage_state='ready' AND o.ref_count>0 AND p.enabled=1 AND p.read_only=0 AND NOT EXISTS(SELECT 1 FROM pan_files f LEFT JOIN pan_moderation_jobs j ON j.file_id=f.file_id WHERE f.object_id=o.object_id AND (f.security_status NOT IN('normal','approved') OR j.status IN('queued','processing','retry_wait','repair_wait'))) AND NOT EXISTS(SELECT 1 FROM pan_storage_migration old WHERE old.object_id=o.object_id AND old.target_pool=m.target_pool AND old.status<>'completed') ORDER BY o.object_id LIMIT 20 ON DUPLICATE KEY UPDATE available_at=IF(status='completed',NOW(),available_at),last_error=IF(status='completed','',last_error),status=IF(status='completed','pending',status)").execute(&app.pool).await?;

 Ok(())
}
async fn archive_tick(app:&App)->Result<()> {
 let target:Option<(String,i64)>=sqlx::query_as("SELECT pool_key,archive_downloads FROM pan_storage_pool WHERE driver='s3' AND enabled=1 AND read_only=0 AND archive_downloads>0 AND public_base_url IS NOT NULL ORDER BY pool_key LIMIT 1").fetch_optional(&app.pool).await?;
 let Some((target,downloads))=target else{return Ok(())};
 let restore:Vec<i64>=sqlx::query_scalar("SELECT o.object_id FROM pan_objects o LEFT JOIN pan_files f ON f.object_id=o.object_id AND f.deleted_at IS NULL LEFT JOIN pan_file_access a ON a.file_id=f.file_id WHERE o.storage_pool=? AND o.storage_state='ready' GROUP BY o.object_id HAVING COUNT(f.file_id)=0 OR SUM(f.visibility<>'public' OR f.security_status NOT IN('normal','approved') OR a.password_hash IS NOT NULL OR COALESCE(a.price_cents,0)>0)>0 LIMIT 20").bind(&target).fetch_all(&app.pool).await?;
 let ids:Vec<i64>=sqlx::query_scalar("SELECT o.object_id FROM pan_objects o JOIN pan_files f ON f.object_id=o.object_id LEFT JOIN pan_file_access a ON a.file_id=f.file_id LEFT JOIN pan_access_daily d ON d.file_id=f.file_id WHERE o.storage_pool='free_local' AND o.storage_state='ready' AND o.read_only=0 AND f.deleted_at IS NULL AND (o.lease_until IS NULL OR o.lease_until<NOW()) GROUP BY o.object_id HAVING SUM(COALESCE(d.full_downloads,0))>=? AND SUM(f.visibility<>'public' OR f.security_status NOT IN('normal','approved') OR a.password_hash IS NOT NULL OR COALESCE(a.price_cents,0)>0)=0 ORDER BY MAX(o.last_access_at) DESC LIMIT 20")
  .bind(downloads).fetch_all(&app.pool).await?;
 if ids.is_empty()&&restore.is_empty(){return Ok(())}
 let mut tx=app.pool.begin().await?;sqlx::query("SELECT lock_name FROM pan_storage_lock WHERE lock_name='migration_queue' FOR UPDATE").fetch_one(&mut *tx).await?;
 let queued:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_storage_migration WHERE status IN('pending','processing')").fetch_one(&mut *tx).await?;
 let mut room=(500-queued).max(0)as usize;
 for id in restore.into_iter().take(room){sqlx::query("INSERT IGNORE INTO pan_storage_migration(object_id,target_pool,created_by,source_bytes) SELECT object_id,'free_local',0,byte_size FROM pan_objects WHERE object_id=?").bind(id).execute(&mut *tx).await?;room=room.saturating_sub(1)}
 for id in ids.into_iter().take(room){sqlx::query("INSERT IGNORE INTO pan_storage_migration(object_id,target_pool,created_by,source_bytes) SELECT object_id,?,0,byte_size FROM pan_objects WHERE object_id=?").bind(&target).bind(id).execute(&mut *tx).await?;}
 tx.commit().await?;Ok(())
}
pub fn start(app:App){
 download_cache::start();
 campaign::start_cleanup(app.clone());
 // ponytail: two fixed lanes bound migration memory and account load; tune only
 // after measuring completed bytes, retries and memory on the live service.
 for large_first in [false,true]{let app=app.clone();crate::drain::spawn(async move{
  let mut timer=tokio::time::interval(Duration::from_secs(3));
  timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
  while crate::drain::tick(&mut timer).await {if migration_tick(&app,large_first).await.is_err(){tracing::warn!("storage migration deferred")}}
 });}
 crate::drain::spawn(async move{let mut timer=tokio::time::interval(Duration::from_secs(3));timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);let mut cycles=0u32;while crate::drain::tick(&mut timer).await {if paid_migration_tick(&app).await.is_err(){tracing::warn!("paid file migration deferred")}if crate::drain::stopping(){break;}if campaign::tick(&app).await.is_err(){tracing::warn!("storage campaign deferred")}cycles=cycles.wrapping_add(1);if crate::drain::stopping(){break;}if cycles%20==1&&migrate_free_local_tick(&app).await.is_err(){tracing::warn!("storage archive selection deferred")}if crate::drain::stopping(){break;}if cycles%100==1&&maintain_free_pool(&app).await.is_err(){tracing::warn!("proactive public-pool cleanup deferred")}}});
}

/// Issue a short-lived R2 capability only after the caller has completed the
/// normal RustPan file/share/payment authorization.
pub async fn delivery_url(app:&App,row:&FileAccess,inline:bool)->Result<Option<String>>{
 let p=pool(app,&row.storage_pool).await?;
 if p.enabled!=1||!matches!(p.driver.as_str(),"s3"|"legacy_s3"){return Ok(None)}
 let pool_key=match row.storage_pool.as_str(){"private_eu"|"legacy_eu"|"legacy_default"=>row.storage_pool.as_str(),_=>return Ok(None)};
 let remote=s3_config(app,&p).await?;
 if !row.object_path.starts_with(&remote.prefix)||!legacy::valid_relative(&row.object_path){return Err(unavailable())}
 let base=crate::env("RUSTPAN_R2_DELIVERY_URL","");
 if base.is_empty(){return Ok(None)}
 let origin=reqwest::Url::parse(&base).map_err(|_|unavailable())?;
 if origin.scheme()!="https"||!origin.username().is_empty()||origin.password().is_some()||origin.query().is_some()||origin.fragment().is_some()||origin.path()!="/"{return Err(unavailable())}
 let object=URL_SAFE_NO_PAD.encode(row.object_path.as_bytes());
 let name=URL_SAFE_NO_PAD.encode(row.name.as_bytes());
 let expires=Utc::now().timestamp()+6*60*60;
 let disposition=if inline{"1"}else{"0"};
 let message=format!("v1\n{pool_key}\n{object}\n{expires}\n{disposition}\n{name}");
 let key=hmac(&app.key,b"rustpan-r2-delivery-key-v1");
 let signature=hex::encode(hmac(&key,message.as_bytes()));
 Ok(Some(format!("{}/r/{pool_key}/{object}?e={expires}&i={disposition}&n={name}&s={signature}",origin.origin().ascii_serialization())))
}

pub async fn handle(app:&App,a:&auth::Actor,i:&Input)->Result<Option<Response>>{
 if !i.path.starts_with("pan/manage/storage/"){return Ok(None)}
 a.require("pan:storage:list")?;
 let response=match(i.method.as_str(),i.path.as_str()){
  ("GET","pan/manage/storage/pools")=>{
   let pools=db::rows(&app.pool,"SELECT p.*,CAST(COALESCE(s.object_count,0) AS SIGNED) object_count,CAST(COALESCE(s.physical_bytes,0) AS SIGNED) physical_bytes,CAST(COALESCE(s.reference_count,0) AS SIGNED) reference_count FROM pan_storage_pool p LEFT JOIN (SELECT storage_pool,COUNT(*) object_count,SUM(byte_size) physical_bytes,SUM(ref_count) reference_count FROM pan_objects GROUP BY storage_pool)s ON s.storage_pool=p.pool_key ORDER BY p.pool_key",&[]).await?;data(json!({"pools":pools,"cacheLimitBytes":CACHE_LIMIT,"migrationQueueLimit":500,"publicStorage":public_pool_overview(app).await?}))
  }
  ("POST"|"PUT","pan/manage/storage/pools")=>{save_pool(app,a,i).await?;data(json!({"saved":true}))}
  ("POST","pan/manage/storage/health")=>{
   let p=pool(app,&i.s("poolKey")).await?;if p.driver=="local"{let root=pan_files::data_root();let m=fs::metadata(root).await.map_err(io_error)?;if !m.is_dir(){return Err(unavailable())}}
   else if p.driver=="legacy_local"{legacy::configured()?;let key:Option<String>=sqlx::query_scalar("SELECT object_path FROM pan_objects WHERE storage_pool=? AND read_only=1 AND storage_state='ready' LIMIT 1").bind(&p.pool_key).fetch_optional(&app.pool).await?;let _=legacy::open(&key.ok_or_else(unavailable)?).await?;}
   else if p.driver=="quark"{quark::config(app,&p).await?.health().await?}
   else{let s=s3_config(app,&p).await?;let r=s.empty(Method::HEAD,"",&[]).await?;if !r.status().is_success(){return Err(unavailable())}}
   data(json!({"poolKey":p.pool_key,"readConnectivity":true,"objectsCreated":0}))
  }
  ("POST","pan/manage/storage/preflight")=>{
   a.require("pan:storage:migrate")?;let id=db::num(&i.value("objectId"));let o=object(app,id).await?;let p=pool(app,&i.s("targetPool")).await?;
   let source=pool(app,&o.storage_pool).await?;let protected=p.paid_only==0&&(source.paid_only==1||o.read_only==1)&&!(p.pool_key=="free_local"&&source.archive_downloads>0);let allowed=o.storage_state=="ready"&&o.ref_count>0&&p.enabled==1&&p.read_only==0&&p.pool_key!=o.storage_pool&&!protected;
   data(json!({"objectId":id,"byteSize":o.byte_size,"referenceCount":o.ref_count,"sourcePool":o.storage_pool,"targetPool":p.pool_key,"allowed":allowed,"sourceRetainedUntilVerified":true,"createsObjects":false}))
  }
  ("GET","pan/manage/storage/objects")=>{
   let key=i.s("poolKey");let limit=db::num(&i.value("pageSize")).clamp(5,100);let page=db::num(&i.value("pageNum")).max(1);
   let rows=db::rows(&app.pool,"SELECT object_id,storage_pool,sha256,digest_state,md5,byte_size,ref_count,storage_state,read_only,verified_at,created_at FROM pan_objects WHERE (?='' OR storage_pool=?) ORDER BY object_id DESC LIMIT ? OFFSET ?",&[json!(key),json!(key),json!(limit),json!((page-1)*limit)]).await?;
   let count=db::one(&app.pool,"SELECT COUNT(*) total FROM pan_objects WHERE (?='' OR storage_pool=?)",&[json!(key),json!(key)]).await?;json!({"code":200,"rows":rows,"total":count["total"]})
  }
  ("GET","pan/manage/storage/files")=>{
   let key=i.s("poolKey");let query=i.s("query").trim().to_owned();let user_id=db::num(&i.value("userId"));
   if query.chars().count()>180||user_id<0{return Err(AppError::bad("筛选条件无效"))}
   let limit=db::num(&i.value("pageSize")).clamp(5,100);let page=db::num(&i.value("pageNum")).clamp(1,100000);
   let active_only=!matches!(i.s("includeDeleted").as_str(),"true"|"1");
   let filter=" FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE (?='' OR o.storage_pool=?) AND (?='' OR f.name LIKE CONCAT('%',?,'%') OR f.file_id=?) AND (?=0 OR f.user_id=?) AND (?=0 OR f.deleted_at IS NULL)";
   let args=[json!(key),json!(key),json!(query),json!(query),json!(query),json!(user_id),json!(user_id),json!(if active_only{1}else{0})];
   let sql=format!("SELECT f.file_id,f.name,f.user_id,f.object_id,f.byte_size,f.deleted_at,f.created_at,o.storage_pool,o.ref_count,o.storage_state,o.read_only{filter} ORDER BY f.created_at DESC,f.file_id DESC LIMIT ? OFFSET ?");
   let mut page_args=args.to_vec();page_args.push(json!(limit));page_args.push(json!((page-1)*limit));
   let rows=db::rows(&app.pool,&sql,&page_args).await?;
   let count=db::one(&app.pool,&format!("SELECT COUNT(*) total{filter}"),&args).await?;
   json!({"code":200,"rows":rows,"total":count["total"]})
  }
  ("GET","pan/manage/storage/migrations")=>{paged_rows(app,i,"pan_storage_migration","migration_id").await?}
  ("POST","pan/manage/storage/migrations")=>data(queue_migration(app,a,i).await?),
  ("POST","pan/manage/storage/migrations/inactive-paid-r2-to-quark")=>data(campaign::start(app,a,i).await?),
  ("POST","pan/manage/storage/migrations/retry")=>{
   a.require("pan:storage:migrate")?;let mut tx=app.pool.begin().await?;sqlx::query("SELECT lock_name FROM pan_storage_lock WHERE lock_name='migration_queue' FOR UPDATE").fetch_one(&mut *tx).await?;
   let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_storage_migration WHERE status IN ('pending','processing')").fetch_one(&mut *tx).await?;if n>=500{return Err(busy())}
   let changed=sqlx::query("UPDATE pan_storage_migration SET status='pending',attempts=0,available_at=NOW(),last_error='' WHERE migration_id=? AND status='failed'").bind(db::num(&i.value("migrationId"))).execute(&mut *tx).await?.rows_affected();tx.commit().await?;data(json!({"retried":changed==1}))
  }
  ("GET","pan/manage/storage/cleanup-logs")=>paged_rows(app,i,"pan_storage_cleanup_log","cleanup_id").await?,
  ("POST","pan/manage/storage/gc")=>{
   a.require("pan:storage:edit")?;a.superuser()?;
   let removed=tokio::time::timeout(Duration::from_secs(45),gc_once(app)).await.map_err(|_|unavailable())??;
   data(json!({"removedObjects":removed,"preservesReferences":true,"preservesReadOnly":true}))
  }
  ("GET","pan/manage/storage/assignments")=>{let rows=db::rows(&app.pool,"SELECT user_id,pool_key,expires_at,source,updated_at FROM pan_storage_assignment ORDER BY updated_at DESC LIMIT 100",&[]).await?;data(json!(rows))}
  ("PUT","pan/manage/storage/assignments")=>{
   a.require("pan:storage:edit")?;a.superuser()?;let user_id=db::num(&i.value("userId"));let days=db::num(&i.value("days"));let key=i.s("poolKey");let p=pool(app,&key).await?;
   if user_id<1||!(1..=365).contains(&days)||p.enabled!=1||p.read_only!=0{return Err(AppError::bad("用户、期限或存储池无效"))}
   let found:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_user WHERE user_id=? AND delete_time IS NULL").bind(user_id).fetch_one(&app.pool).await?;if found!=1{return Err(AppError::missing())}
   sqlx::query("INSERT INTO pan_storage_assignment(user_id,pool_key,expires_at,source,updated_by) VALUES(?,?,DATE_ADD(NOW(),INTERVAL ? DAY),'admin_test',?) ON DUPLICATE KEY UPDATE pool_key=VALUES(pool_key),expires_at=VALUES(expires_at),source=VALUES(source),updated_by=VALUES(updated_by)").bind(user_id).bind(key).bind(days).bind(a.id()).execute(&app.pool).await?;data(json!({"saved":true,"source":"admin_test"}))
  }
  _=>return Ok(None),
 };Ok(Some(Json(response).into_response()))
}
async fn paged_rows(app:&App,i:&Input,table:&str,id:&str)->Result<Value>{
 let limit=db::num(&i.value("pageSize")).clamp(5,100);let page=db::num(&i.value("pageNum")).max(1);
 // Identifiers are fixed call-site literals, never user inputs.
 let rows=db::rows(&app.pool,&format!("SELECT * FROM {table} ORDER BY {id} DESC LIMIT ? OFFSET ?"),&[json!(limit),json!((page-1)*limit)]).await?;
 let count=db::one(&app.pool,&format!("SELECT COUNT(*) total FROM {table}"),&[]).await?;Ok(json!({"code":200,"rows":rows,"total":count["total"]}))
}
async fn save_pool(app:&App,a:&auth::Actor,i:&Input)->Result<()>{
 a.require("pan:storage:edit")?;a.superuser()?;
 let key=i.s("poolKey");let driver=i.s("driver");let name=i.s("name");let capacity=db::num(&i.value("capacityBytes"));
 if !valid_key(&key)||!["local","s3","quark","legacy_local","legacy_s3"].contains(&driver.as_str())||name.is_empty()||name.chars().count()>80||capacity<0||capacity>1024*1024*1024*1024*1024i64{return Err(AppError::bad("池名称、驱动或容量无效"))}
 if driver=="local"&&!["free_local","paid_local"].contains(&key.as_str()){return Err(AppError::bad("本地池只使用隔离目录中的固定类型"))}
 if ["free_local","paid_local"].contains(&key.as_str())&&driver!="local"{return Err(AppError::bad("固定本地池不能更换驱动"))}
 let capacity=if ["free_local","quark_free"].contains(&key.as_str()){0}else{capacity};
 let enabled=i.body["enabled"].as_bool().unwrap_or(true);let paid=!["free_local","quark_free"].contains(&key.as_str());let read_only=i.body["readOnly"].as_bool().unwrap_or(false);
 let cleanup=false;let target=i.body["targetPercent"].as_i64().unwrap_or(90).clamp(50,100);let batch=i.body["cleanupBatch"].as_i64().unwrap_or(300).clamp(1,300);let idle=i.body["idleDays"].as_i64().unwrap_or(30).clamp(0,3650);
 if driver.starts_with("legacy_")&&!read_only{return Err(AppError::bad("历史来源必须保持只读"))}
 if driver=="legacy_local"{legacy::configured()?;}
 let config_ref=if ["s3","quark","legacy_s3"].contains(&driver.as_str()){Some(db::num(&i.value("configRef")))}else{None};let fallback=i.s("fallbackPool");
 if !fallback.is_empty()&&!(["s3","quark"].contains(&driver.as_str())&&fallback=="paid_local"){return Err(AppError::bad("只允许明确选择付费本地兜底池"))}
 let public_base=i.s("publicBaseUrl");let archive_downloads=db::num(&i.value("archiveDownloads")).clamp(0,1_000_000);
 let public_base_url=if public_base.is_empty(){None}else{let u=reqwest::Url::parse(&public_base).map_err(|_|AppError::bad("直连域名必须是完整HTTPS地址"))?;if u.scheme()!="https"||!u.username().is_empty()||u.password().is_some()||u.query().is_some()||u.fragment().is_some()||u.path()!="/"||u.origin().ascii_serialization()==app.url{return Err(AppError::bad("直连域名只接受独立的HTTPS origin"))}Some(u.origin().ascii_serialization())};
 if (public_base_url.is_some()||archive_downloads>0)&&driver!="s3"{return Err(AppError::bad("长期直连只支持独立R2/S3池"))}
 if public_base_url.is_some()&&archive_downloads<1{return Err(AppError::bad("启用直连时请设置至少1次完整下载的迁移阈值"))}
 let p=Pool{pool_key:key.clone(),driver:driver.clone(),name:name.clone(),enabled:enabled as i8,paid_only:paid as i8,read_only:read_only as i8,config_ref,capacity_bytes:capacity,cleanup_enabled:cleanup as i8,target_percent:target as i32,cleanup_batch:batch as i32,idle_days:idle as i32,fallback_pool:if fallback.is_empty(){None}else{Some(fallback)},public_base_url,archive_downloads};
 if ["s3","legacy_s3"].contains(&driver.as_str()){let remote=s3_config(app,&p).await?;if remote.read_only&&!read_only{return Err(AppError::bad("已知公开或只读的来源只能建只读池；新文件需独立私有桶"))}}
 if driver=="quark"{let remote=quark::config(app,&p).await?;if remote.read_only&&!read_only{return Err(AppError::bad("只读夸克连接只能建只读池"))}}
 let mut tx=app.pool.begin().await?;
 if archive_downloads>0{let other:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_storage_pool WHERE pool_key<>? AND archive_downloads>0").bind(&key).fetch_one(&mut *tx).await?;if other>0{return Err(AppError::bad("只能启用一个公共长期下载池"))}}
 let old:Option<Pool>=sqlx::query_as(&format!("{POOL_SQL} WHERE pool_key=? FOR UPDATE")).bind(&key).fetch_optional(&mut *tx).await?;
 if let Some(old)=old{
  let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_objects WHERE storage_pool=?").bind(&key).fetch_one(&mut *tx).await?;
  if count>0&&(old.driver!=driver||old.config_ref!=config_ref||old.read_only==1&&!read_only){return Err(AppError::bad("已有对象的池不能修改驱动/配置引用或解除只读保护"))}
 }
 sqlx::query("INSERT INTO pan_storage_pool(pool_key,driver,name,enabled,paid_only,read_only,config_ref,capacity_bytes,cleanup_enabled,target_percent,cleanup_batch,idle_days,fallback_pool,public_base_url,archive_downloads,updated_by) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE name=VALUES(name),enabled=VALUES(enabled),read_only=VALUES(read_only),config_ref=VALUES(config_ref),capacity_bytes=VALUES(capacity_bytes),cleanup_enabled=VALUES(cleanup_enabled),target_percent=VALUES(target_percent),cleanup_batch=VALUES(cleanup_batch),idle_days=VALUES(idle_days),fallback_pool=VALUES(fallback_pool),public_base_url=VALUES(public_base_url),archive_downloads=VALUES(archive_downloads),updated_by=VALUES(updated_by)")
  .bind(key).bind(driver).bind(name).bind(enabled as i8).bind(paid as i8).bind(read_only as i8).bind(config_ref).bind(capacity).bind(cleanup as i8).bind(target as i32).bind(batch as i32).bind(idle as i32).bind(p.fallback_pool).bind(p.public_base_url).bind(p.archive_downloads).bind(a.id()).execute(&mut *tx).await?;tx.commit().await?;Ok(())
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn paid_s3_keys_are_grouped_by_user(){let sha="a".repeat(64);assert_eq!(s3_object_key("rustpan/v1/","private_eu",Some(42),&sha,"generation"),format!("rustpan/v1/users/42/objects/private_eu/aa/{sha}-generation"));assert_eq!(s3_object_key("rustpan/v1/","private_eu",None,&sha,"generation"),format!("rustpan/v1/shared/objects/private_eu/aa/{sha}-generation"));}
 #[test]fn s3_encoding_and_hmac(){assert_eq!(encode("a b/+中",true),"a%20b/%2B%E4%B8%AD");assert_eq!(hex::encode(hmac(&[0x0b;20],b"Hi There")),"b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");}
 #[test]fn range_boundaries(){assert_eq!(parse_range(Some("bytes=-3"),10),Ok((7,3,true)));assert_eq!(parse_range(Some("bytes=3-99"),10),Ok((3,7,true)));assert!(parse_range(Some("bytes=10-"),10).is_err());assert!(parse_range(Some("bytes=1-2,4-5"),10).is_err());assert!(parse_range(Some("bytes=-0"),10).is_err());}
 #[test]fn multipart_response_parsing(){assert_eq!(xml_value("<InitiateMultipartUploadResult><UploadId>example-id</UploadId></InitiateMultipartUploadResult>","UploadId").unwrap(),"example-id");assert!(xml_value("<Error><Message>failed</Message></Error>","ETag").is_err());}
}
