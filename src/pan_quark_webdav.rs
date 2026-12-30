//! Quark storage through a private WebDAV gateway (quarkdrive-webdav or OpenList).
//! Only RustPan-generated object keys are accepted; the gateway credential stays server-side.
use super::{Pool,BUFFER,OP_SECONDS,encode,unavailable};
use crate::{App,AppError,Result,db,pan_accounts};
use axum::{body::Bytes,http::{Method,StatusCode,header}};
use reqwest::{Client,Url};
use futures_util::{Stream,StreamExt};
use std::{path::Path,pin::Pin,sync::{Arc,OnceLock},time::Duration};
use tokio::{fs,io::{AsyncReadExt,AsyncSeekExt}};
use tokio::sync::Semaphore;
use tokio_util::io::ReaderStream;

#[derive(Clone)]
pub(super) struct Quark{base:Url,user:String,password:String,pub(super) prefix:String,pub(super) read_only:bool,client:Client}
pub(super) const STRIPE_MIN:u64=64*1024*1024;
const STRIPE_SUFFIX:&str=".ml4";
const RANGE_CHUNK:u64=16*1024*1024;
static RANGE_BUFFERS:OnceLock<Arc<Semaphore>>=OnceLock::new();

pub(super) fn is_striped(key:&str)->bool{key.ends_with(STRIPE_SUFFIX)}
pub(super) fn striped_key(key:String)->String{format!("{key}{STRIPE_SUFFIX}")}
fn stripe_width(size:u64)->u64{size.div_ceil(4)}
fn stripe_len(size:u64,index:u64)->u64{size.saturating_sub(index*stripe_width(size)).min(stripe_width(size))}
fn part_key(key:&str,index:u64)->String{format!("{key}.part{index}")}

fn valid_path(path:&str)->bool{
 !path.is_empty()&&path.len()<=512&&path.is_ascii()&&!path.starts_with('/')&&
 path.split('/').all(|part|!part.is_empty()&&part!="."&&part!=".."&&part.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b)))
}

pub(super) async fn config(app:&App,p:&Pool)->Result<Quark>{
 let cfg=pan_accounts::integration_config(app,"storage").await?;
 let v=cfg["quark"].as_array().and_then(|a|a.iter().find(|v|Some(db::num(&v["legacyId"]))==p.config_ref)).ok_or_else(unavailable)?;
 if v["enabled"]!=true{return Err(unavailable())}
 let raw=db::scalar(&v["endpoint"]);let mut base=Url::parse(&raw).map_err(|_|unavailable())?;
 let local_private=base.scheme()=="http"&&base.host_str()==Some("127.0.0.1")&&base.port().is_some();
 if (base.scheme()!="https"&&!local_private)||!base.username().is_empty()||base.password().is_some()||base.query().is_some()||base.fragment().is_some()||base.host_str().is_none()||base.path_segments().is_none()||base.path_segments().is_some_and(|segments|segments.into_iter().any(|s|s=="."||s=="..")){return Err(unavailable())}
 if !base.path().ends_with('/') {base.set_path(&format!("{}/",base.path()));}
 let prefix=db::scalar(&v["objectPrefix"]);if !prefix.starts_with("rustpan/")||!valid_path(prefix.trim_end_matches('/'))||prefix.len()>120{return Err(unavailable())}
 let user=db::scalar(&v["username"]);let password=db::scalar(&v["password"]);if user.is_empty()||password.is_empty(){return Err(unavailable())}
 let client=Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(OP_SECONDS)).build().map_err(|_|unavailable())?;
 Ok(Quark{base,user,password,prefix:format!("{}/",prefix.trim_end_matches('/')),read_only:v["readOnly"]==true,client})
}
impl Quark{
 fn url(&self,key:&str)->Result<String>{if !valid_path(key)||!key.starts_with(&self.prefix){return Err(AppError::forbidden())}Ok(format!("{}{}",self.base,encode(key,true)))}
 pub(super) fn validate_key(&self,key:&str)->Result<()>{self.url(key).map(|_|())}
 fn request(&self,method:Method,url:&str)->reqwest::RequestBuilder{self.client.request(method,url).basic_auth(&self.user,Some(&self.password))}
 pub(super) async fn health(&self)->Result<()>{
  let method=Method::from_bytes(b"PROPFIND").map_err(|_|unavailable())?;
  let r=self.request(method,self.base.as_str()).header("Depth","0").send().await.map_err(|_|unavailable())?;
  if r.status()!=StatusCode::MULTI_STATUS{return Err(unavailable())}Ok(())
 }
 pub(super) async fn read(&self,key:&str,head:bool,range:Option<(u64,u64)>)->Result<reqwest::Response>{
  let url=self.url(key)?;let mut request=self.request(if head{Method::HEAD}else{Method::GET},&url);
  if let Some((start,end))=range{request=request.header(header::RANGE,format!("bytes={start}-{end}"));}
  request.send().await.map_err(|_|unavailable())
 }
 pub(super) async fn migration_get(&self,key:&str)->Result<reqwest::Response>{self.request(Method::GET,&self.url(key)?).timeout(Duration::from_secs(super::campaign::MIGRATION_SECONDS)).send().await.map_err(|_|unavailable())}
 pub(super) async fn get(&self,key:&str,range:Option<(u64,u64)>)->Result<reqwest::Response>{self.read(key,false,range).await}
 pub(super) fn parallel_chunks(&self,key:&str,start:u64,len:u64,total:u64)->impl Stream<Item=Result<Bytes>>+Send+'static{
  let q=self.clone();let key=key.to_owned();let mut ranges=Vec::new();let mut cursor=start;let end=start.saturating_add(len).min(total);
  while cursor<end{
   let (part,offset,available,part_total)=if is_striped(&key){
    let width=stripe_width(total);let index=cursor/width;
    (part_key(&key,index),cursor-index*width,stripe_len(total,index),stripe_len(total,index))
   }else{(key.clone(),cursor,total,total)};
   let n=(end-cursor).min(RANGE_CHUNK).min(available-offset);
   ranges.push((part,offset,n,part_total));cursor+=n;
  }
  let buffers=RANGE_BUFFERS.get_or_init(||Arc::new(Semaphore::new(16))).clone();
  futures_util::stream::iter(ranges).map(move |(part,a,n,part_total)|{
   let q=q.clone();let buffers=buffers.clone();async move{
    let permit=buffers.acquire_owned().await.map_err(|_|unavailable())?;
    let b=a+n-1;let r=q.get(&part,Some((a,b))).await?;
    if r.status()!=StatusCode::PARTIAL_CONTENT||r.headers().get(header::CONTENT_LENGTH).and_then(|v|v.to_str().ok()).and_then(|v|v.parse::<u64>().ok()).is_some_and(|v|v!=n){return Err(unavailable())}
    if r.headers().get(header::CONTENT_RANGE).is_some_and(|h|h.to_str().ok()!=Some(format!("bytes {a}-{b}/{part_total}").as_str())){return Err(unavailable())}
    let bytes=r.bytes().await.map_err(|_|unavailable())?;if bytes.len() as u64!=n{return Err(unavailable())}Ok((bytes,permit))
   }
  }).buffered(4).map(|result|result.map(|(bytes,_permit)|bytes))
 }
 pub(super) async fn verify(&self,key:&str,size:i64)->Result<()>{
  if is_striped(key){
   let size=size as u64;
   let mut checks=futures_util::stream::iter(0..4u64).map(|index|{
    let q=self.clone();let part=part_key(key,index);async move{q.verify_raw(&part,stripe_len(size,index) as i64).await}
   }).buffer_unordered(4);
   while let Some(result)=checks.next().await{result?}return Ok(())
  }
  self.verify_raw(key,size).await
 }
 async fn verify_raw(&self,key:&str,size:i64)->Result<()>{
  let method=Method::from_bytes(b"PROPFIND").map_err(|_|unavailable())?;
  let r=self.request(method,&self.url(key)?).header("Depth","0").send().await.map_err(|_|unavailable())?;
  if r.status()!=StatusCode::MULTI_STATUS{return Err(unavailable())}
  let xml=super::response_text(r).await?;
  let actual=super::xml_value(&xml,"getcontentlength")?.parse::<i64>().map_err(|_|unavailable())?;
  if actual!=size{return Err(unavailable())}Ok(())
 }
 pub(super) async fn delete(&self,key:&str)->Result<()>{
  if self.read_only{return Err(AppError::forbidden())}
  if is_striped(key){
   let mut failed=false;
   for index in 0..4u64{if self.delete_raw(&part_key(key,index)).await.is_err(){failed=true}}
   return if failed{Err(unavailable())}else{Ok(())}
  }
  self.delete_raw(key).await
 }
 async fn delete_raw(&self,key:&str)->Result<()>{
  let r=self.request(Method::DELETE,&self.url(key)?).send().await.map_err(|_|unavailable())?;
  if !r.status().is_success()&&r.status()!=StatusCode::NOT_FOUND{return Err(unavailable())}Ok(())
 }
 async fn mkdirs(&self,key:&str)->Result<()>{
  let mut current=String::new();let method=Method::from_bytes(b"MKCOL").map_err(|_|unavailable())?;
  for part in key.split('/').take(key.split('/').count()-1){
   if !current.is_empty(){current.push('/')};current.push_str(part);
   let url=format!("{}{}/",self.base,encode(&current,true));
   let r=self.request(method.clone(),&url).send().await.map_err(|_|unavailable())?;
   if !matches!(r.status(),StatusCode::CREATED|StatusCode::METHOD_NOT_ALLOWED){return Err(unavailable())}
  }Ok(())
 }
 pub(super) async fn upload_stream(&self,key:&str,size:i64,md5:&str,sha1:&str,stream:Pin<Box<dyn Stream<Item=std::result::Result<Bytes,std::io::Error>>+Send>>)->Result<()>{
  if self.read_only||is_striped(key){return Err(AppError::bad("流式迁移目标无效"))}
  // Only the local no-disk uploader accepts these precomputed digests. Never fall back to the spooling gateway.
  if self.base.host_str()!=Some("127.0.0.1")||self.base.port()!=Some(17884){return Err(AppError::bad("无缓存迁移要求本机专用上传通道"))}
  let mut url=Url::parse(&self.url(key)?).map_err(|_|unavailable())?;url.set_port(Some(17886)).map_err(|_|unavailable())?;
  let r=self.request(Method::PUT,url.as_str()).header("X-Content-Md5",md5).header("X-Content-Sha1",sha1).timeout(Duration::from_secs(super::campaign::MIGRATION_SECONDS)).header(header::CONTENT_LENGTH,size).body(reqwest::Body::wrap_stream(stream)).send().await.map_err(|_|unavailable())?;
  if !matches!(r.status(),StatusCode::CREATED|StatusCode::NO_CONTENT|StatusCode::OK){return Err(unavailable())}
  // The upload bridge invalidates the gateway directory cache. Quark can still
  // take a moment to expose a newly committed object to its directory API.
  for _ in 0..5{if self.verify_raw(key,size).await.is_ok(){return Ok(())}tokio::time::sleep(std::time::Duration::from_secs(2)).await;}
  self.verify_raw(key,size).await
 }
 pub(super) async fn upload(&self,key:&str,source:&Path,size:i64)->Result<()>{
  if self.read_only{return Err(AppError::forbidden())}
  self.mkdirs(key).await?;
  if is_striped(key){
   let size=size as u64;let source=source.to_path_buf();
   let results:Vec<_>=futures_util::stream::iter(0..4u64).map(|index|{
    let q=self.clone();let source=source.clone();let part=part_key(key,index);async move{
     q.upload_raw(&part,&source,index*stripe_width(size),stripe_len(size,index)).await
    }
   }).buffer_unordered(4).collect().await;
   if results.iter().any(Result::is_err){let _=self.delete(key).await;return Err(unavailable())}
  }else{self.upload_raw(key,source,0,size as u64).await?}
  self.verify(key,size).await
 }
 async fn upload_raw(&self,key:&str,source:&Path,offset:u64,size:u64)->Result<()>{
  let url=self.url(key)?;let mut file=fs::File::open(source).await.map_err(super::io_error)?;
  file.seek(std::io::SeekFrom::Start(offset)).await.map_err(super::io_error)?;
  let r=self.request(Method::PUT,&url).header(header::CONTENT_LENGTH,size).body(reqwest::Body::wrap_stream(ReaderStream::with_capacity(file.take(size),BUFFER))).send().await.map_err(|_|unavailable())?;
  if !matches!(r.status(),StatusCode::CREATED|StatusCode::NO_CONTENT|StatusCode::OK){return Err(unavailable())}
  self.verify_raw(key,size as i64).await
 }
}
pub(super) async fn upload(app:&App,p:&Pool,key:&str,source:&Path,size:i64)->Result<()>{config(app,p).await?.upload(key,source,size).await}
pub(super) async fn upload_stream(app:&App,p:&Pool,key:&str,size:i64,md5:&str,sha1:&str,stream:Pin<Box<dyn Stream<Item=std::result::Result<Bytes,std::io::Error>>+Send>>)->Result<()>{config(app,p).await?.upload_stream(key,size,md5,sha1,stream).await}

#[cfg(test)]
pub(super) fn test_connection(base:Url)->Quark{
 Quark{base,user:"test".into(),password:"test".into(),prefix:"rustpan/v1/".into(),read_only:true,client:Client::new()}
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn object_paths_are_private_and_canonical(){assert!(valid_path("rustpan/v1/users/42/objects/quark/a1/name"));for bad in ["/rustpan/a","rustpan/../a","rustpan//a","rustpan/a?x","rustpan/é"]{assert!(!valid_path(bad),"{bad}")}}
 #[tokio::test]async fn webdav_round_trip_and_range(){
  use axum::{Router,body::Bytes,extract::{Path as RoutePath,State},http::{HeaderMap,StatusCode as Code},routing::any};
  use std::{collections::{HashMap,HashSet},sync::Arc};
  use tokio::sync::Mutex;
  #[derive(Default)]struct Store{folders:HashSet<String>,files:HashMap<String,Vec<u8>>}
  async fn endpoint(State(store):State<Arc<Mutex<Store>>>,RoutePath(key):RoutePath<String>,method:Method,headers:HeaderMap,body:Bytes)->(Code,HeaderMap,Vec<u8>){
   let out=HeaderMap::new();if headers.get(header::AUTHORIZATION).is_none(){return(Code::UNAUTHORIZED,out,vec![])}
   let mut state=store.lock().await;
   match method.as_str(){
    "MKCOL"=>{if !key.ends_with('/') {return(Code::BAD_REQUEST,out,vec![])}let parent=key.trim_end_matches('/').rsplit_once('/').map(|(p,_)|format!("{p}/")).unwrap_or_default();if !parent.is_empty()&&!state.folders.contains(&parent){return(Code::CONFLICT,out,vec![])}if !state.folders.insert(key){return(Code::METHOD_NOT_ALLOWED,out,vec![])}(Code::CREATED,out,vec![])},
    "PUT"=>{state.files.insert(key,body.to_vec());(Code::CREATED,out,vec![])},
    "PROPFIND"=>{let Some(bytes)=state.files.get(&key)else{return(Code::NOT_FOUND,out,vec![])};let xml=format!("<d:multistatus xmlns:d=\"DAV:\"><d:response><d:propstat><d:prop><d:getcontentlength>{}</d:getcontentlength></d:prop></d:propstat></d:response></d:multistatus>",bytes.len());(Code::MULTI_STATUS,out,xml.into_bytes())},
    "HEAD"|"GET"=>{let Some(bytes)=state.files.get(&key)else{return(Code::NOT_FOUND,out,vec![])};let range=headers.get(header::RANGE).and_then(|v|v.to_str().ok());if let Some(range)=range{let Some((a,b))=range.strip_prefix("bytes=").and_then(|v|v.split_once('-'))else{return(Code::BAD_REQUEST,out,vec![])};let (Ok(a),Ok(b))=(a.parse::<usize>(),b.parse::<usize>())else{return(Code::BAD_REQUEST,out,vec![])};return(Code::PARTIAL_CONTENT,out,bytes[a..=b].to_vec())}(Code::OK,out,if method==Method::HEAD{vec![]}else{bytes.clone()})},
    "DELETE"=>{state.files.remove(&key);(Code::NO_CONTENT,out,vec![])},
    _=>(Code::METHOD_NOT_ALLOWED,out,vec![])
   }
  }
  let store=Arc::new(Mutex::new(Store::default()));let app=Router::new().route("/{*key}",any(endpoint)).with_state(store.clone());
  let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
  let q=Quark{base:Url::parse(&format!("http://{addr}/")).unwrap(),user:"admin".into(),password:"test".into(),prefix:"rustpan/v1/".into(),read_only:false,client:Client::new()};
  let key="rustpan/v1/users/42/objects/quark/aa/test";let file=std::env::temp_dir().join(format!("rustpan-quark-{}",crate::auth::random_hex(8)));
  fs::write(&file,b"abcdef").await.unwrap();q.upload(key,&file,6).await.unwrap();q.verify(key,6).await.unwrap();
  assert_eq!(q.get(key,Some((1,3))).await.unwrap().bytes().await.unwrap().as_ref(),b"bcd");q.delete(key).await.unwrap();assert_eq!(q.get(key,None).await.unwrap().status(),Code::NOT_FOUND);
  let large_key="rustpan/v1/users/42/objects/quark/aa/large";
  let large=vec![0x5au8;RANGE_CHUNK as usize+1];store.lock().await.files.insert(large_key.into(),large.clone());
  let chunks:Vec<_>=q.parallel_chunks(large_key,0,large.len() as u64,large.len() as u64).collect().await;
  assert_eq!(chunks.len(),2);assert_eq!(chunks.into_iter().map(|v|v.unwrap()).flat_map(|v|v.to_vec()).collect::<Vec<_>>(),large);
  let virtual_key=striped_key("rustpan/v1/users/42/objects/quark/aa/striped".into());
  fs::write(&file,b"abcdefghijklm").await.unwrap();q.upload(&virtual_key,&file,13).await.unwrap();q.verify(&virtual_key,13).await.unwrap();
  let parts:Vec<_>=q.parallel_chunks(&virtual_key,2,9,13).collect().await;
  assert_eq!(parts.into_iter().map(|v|v.unwrap()).flat_map(|v|v.to_vec()).collect::<Vec<_>>(),b"cdefghijk");
  q.delete(&virtual_key).await.unwrap();for index in 0..4{assert!(!store.lock().await.files.contains_key(&part_key(&virtual_key,index)))}
  fs::remove_file(file).await.unwrap();
 }
}
