//! Bounded asynchronous telemetry. Bytes mean body bytes emitted to the HTTP transport.
use crate::{App,AppError,Result,Input,auth,data,db,pan_files::FileAccess};
use axum::{body::{Body,BodyDataStream,Bytes},extract::{ConnectInfo,Request,State},http::{Method,header},middleware::Next,response::{IntoResponse,Response},Json};
use futures_util::Stream;
use serde_json::{Value,json};
use std::{collections::BTreeMap,net::SocketAddr,pin::Pin,sync::{OnceLock,atomic::{AtomicU64,Ordering}},task::{Context,Poll},time::{Duration,Instant}};
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct ContentInfo{pub owner:i64,pub file:String,pub kind:&'static str}
pub fn content(mut response:Response,file:&FileAccess,inline:bool)->Response{
    response.extensions_mut().insert(ContentInfo{owner:file.user_id.unwrap_or(0),file:file.file_id.clone(),kind:if inline{"preview"}else{"download"}});response
}
struct Event{owner:i64,file:String,kind:String,method:String,path:String,ip:String,source:String,status:i32,bytes:i64,complete:bool,elapsed:i64,at:chrono::NaiveDateTime}
static CHANNEL:OnceLock<mpsc::Sender<Event>>=OnceLock::new();
static DROPPED:AtomicU64=AtomicU64::new(0);
fn submit(event:Event){if CHANNEL.get().is_none_or(|tx|tx.try_send(event).is_err()){DROPPED.fetch_add(1,Ordering::Relaxed);}}
struct Observed{body:Pin<Box<BodyDataStream>>,event:Option<Event>,started:Instant,expected:Option<u64>,sent:u64,failed:bool}
impl Observed{
    fn finish(&mut self,eof:bool){if let Some(mut event)=self.event.take(){event.bytes=self.sent.min(i64::MAX as u64)as i64;event.complete=(eof||self.expected==Some(self.sent))&&!self.failed&&event.status<400;event.elapsed=self.started.elapsed().as_millis().min(i64::MAX as u128)as i64;submit(event);}}
}
impl Stream for Observed{
    type Item=std::result::Result<Bytes,axum::Error>;
    fn poll_next(mut self:Pin<&mut Self>,cx:&mut Context<'_>)->Poll<Option<Self::Item>>{
        match self.body.as_mut().poll_next(cx){
            Poll::Ready(Some(Ok(bytes)))=>{self.sent=self.sent.saturating_add(bytes.len()as u64);Poll::Ready(Some(Ok(bytes)))},
            Poll::Ready(Some(Err(error)))=>{self.failed=true;self.finish(false);Poll::Ready(Some(Err(error)))},
            Poll::Ready(None)=>{let size_ok=self.expected.is_none_or(|v|v==self.sent);self.failed|=!size_ok;self.finish(true);Poll::Ready(None)},
            Poll::Pending=>Poll::Pending,
        }
    }
}
impl Drop for Observed{fn drop(&mut self){self.finish(false);}}
fn safe_path(path:&str)->String{
    if path.len()>220{return "/[long-path]".into();}
    if path.starts_with("/admin/assets/")||path.starts_with("/portal/assets/"){return "/assets/*".into();}
    // Old path passwords use '&'; do not record them or anything after a query.
    let decoded=percent_encoding::percent_decode_str(path).decode_utf8_lossy();
    decoded.split(['&','?']).next().unwrap_or("/").chars().take(220).collect()
}
fn source(headers:&axum::http::HeaderMap)->String{
    source_origin(headers.get(header::REFERER).and_then(|h|h.to_str().ok()))
}
fn source_origin(referer: Option<&str>) -> String {
    referer.and_then(|v|reqwest::Url::parse(v).ok())
        .filter(|u|matches!(u.scheme(),"http"|"https")).map(|u|u.origin().ascii_serialization()).filter(|v|v.len()<=255).unwrap_or_default()
}
#[derive(serde::Deserialize)]
pub(crate) struct EdgeDelivery {
    pub owner: i64,
    pub bytes: i64,
    pub(crate) ip: Option<std::net::IpAddr>,
    pub(crate) referer: Option<String>,
    pub complete: bool,
    pub(crate) elapsed_ms: u32,
}
pub(crate) fn report_delivery(report: EdgeDelivery, file: String, path: &str, inline: bool, status: i32) {
    submit(Event {
        owner: report.owner, file, path: safe_path(path),
        kind: if inline { "preview" } else { "download" }.into(),
        method: "GET".into(), status, bytes: report.bytes, complete: report.complete,
        ip: report.ip.map(|ip| ip.to_string()).unwrap_or_default(),
        source: source_origin(report.referer.as_deref()),
        elapsed: i64::from(report.elapsed_ms), at: chrono::Utc::now().naive_utc(),
    });
}
pub async fn observe(State(_app):State<App>,request:Request,next:Next)->Response{
    if request.uri().path().starts_with("/__rustpan-hot/") || request.uri().path()=="/__rustpan-regional-report" {
        return next.run(request).await;
    }
    let started=Instant::now();let method=request.method().clone();
    let path=safe_path(request.uri().path());
    let ip=request.extensions().get::<ConnectInfo<SocketAddr>>().map(|peer|crate::request_context::client_ip(peer.0,request.headers()));
    let source=source(request.headers());let at=chrono::Utc::now().naive_utc();
    let response=next.run(request).await;
    if response.extensions().get::<crate::pan_regional::Handoff>().is_some() {
        return response;
    }
    let info=response.extensions().get::<ContentInfo>().cloned();let status=response.status();
    let expected=if method==Method::HEAD{Some(0)}else{response.headers().get(header::CONTENT_LENGTH).and_then(|v|v.to_str().ok()).and_then(|s|s.parse().ok())};
    let event=Event{owner:info.as_ref().map_or(0,|i|i.owner),file:info.as_ref().map_or_else(String::new,|i|i.file.clone()),kind:info.map_or_else(||"request".into(),|i|i.kind.into()),method:method.to_string(),path,ip:ip.map(|p|p.to_string()).unwrap_or_default(),source,status:status.as_u16()as i32,bytes:0,complete:false,elapsed:0,at};
    let(parts,body)=response.into_parts();
    Response::from_parts(parts,Body::from_stream(Observed{body:Box::pin(body.into_data_stream()),event:Some(event),started,expected,sent:0,failed:false}))
}
async fn write_batch(app:&App,batch:Vec<Event>)->Result<()>{
    let mut tx=app.pool.begin().await?;
    for e in batch{
        // Direct 200 responses count when the stream completes. A signed R2 handoff is a
        // successful authorized download start; Cloudflare separately supplies actual bytes.
        let full=counts_download(&e);
        let range=e.method=="GET"&&e.status==206;
        let preview=e.kind=="preview"&&e.method=="GET"&&e.status<400;
        let head=e.method=="HEAD";
        let failed=!e.complete;
        sqlx::query("INSERT INTO pan_access_event(owner_id,file_id,kind,method,path,client_ip,source_origin,response_status,emitted_bytes,complete,elapsed_ms,created_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(e.owner).bind(&e.file).bind(&e.kind).bind(&e.method).bind(e.path).bind(e.ip).bind(e.source).bind(e.status).bind(e.bytes).bind(e.complete).bind(e.elapsed).bind(e.at).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO pan_access_daily(day,owner_id,file_id,requests,full_downloads,range_requests,previews,head_requests,failed_streams,emitted_bytes) VALUES(?,?,?,1,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE requests=requests+1,full_downloads=full_downloads+VALUES(full_downloads),range_requests=range_requests+VALUES(range_requests),previews=previews+VALUES(previews),head_requests=head_requests+VALUES(head_requests),failed_streams=failed_streams+VALUES(failed_streams),emitted_bytes=emitted_bytes+VALUES(emitted_bytes)")
            .bind(e.at.date()).bind(e.owner).bind(e.file).bind(full as i32).bind(range as i32).bind(preview as i32).bind(head as i32).bind(failed as i32).bind(e.bytes).execute(&mut *tx).await?;
    }
    tx.commit().await?;Ok(())
}
fn counts_download(e:&Event)->bool{e.kind=="download"&&e.method=="GET"&&e.complete&&(e.status==200||e.status==307)}
pub fn start(app:App){
    let(tx,mut rx)=mpsc::channel::<Event>(4096);if CHANNEL.set(tx).is_err(){return;}
    crate::drain::spawn(async move{
        let mut timer=tokio::time::interval(Duration::from_secs(1));let mut clean=Instant::now();
        loop{
            let done=tokio::select!{biased; _=crate::drain::requests_done()=>true,_=timer.tick()=>false};
            if done {rx.close();}
            let mut batch=Vec::with_capacity(256);while batch.len()<256{match rx.try_recv(){Ok(e)=>batch.push(e),Err(_)=>break}}
            if !batch.is_empty(){let count=batch.len()as u64;if write_batch(&app,batch).await.is_err(){DROPPED.fetch_add(count,Ordering::Relaxed);}}
            if done && rx.is_empty(){break;}
            if !crate::drain::stopping() && clean.elapsed()>Duration::from_secs(60){
                let _=cleanup_once(&app).await;clean=Instant::now();
            }
        }
    });
}
pub async fn cleanup_once(app:&App)->Result<()>{
    sqlx::query("DELETE FROM pan_access_event WHERE created_at<DATE_SUB(NOW(),INTERVAL 7 DAY) ORDER BY event_id LIMIT 5000").execute(&app.pool).await?;
    let cutoff:Option<i64>=sqlx::query_scalar("SELECT event_id FROM pan_access_event ORDER BY event_id DESC LIMIT 1 OFFSET 199999").fetch_optional(&app.pool).await?;
    if let Some(cutoff)=cutoff{sqlx::query("DELETE FROM pan_access_event WHERE event_id<? ORDER BY event_id LIMIT 20000").bind(cutoff).execute(&app.pool).await?;}
    sqlx::query("DELETE FROM pan_access_daily WHERE day<DATE_SUB(UTC_DATE(),INTERVAL 365 DAY) LIMIT 5000").execute(&app.pool).await?;
    sqlx::query("DELETE FROM pan_api_key WHERE expires_at<DATE_SUB(NOW(),INTERVAL 90 DAY) OR revoked_at<DATE_SUB(NOW(),INTERVAL 90 DAY) LIMIT 1000").execute(&app.pool).await?;
    Ok(())
}
const METRICS:&str="CAST(COALESCE(SUM(requests),0) AS SIGNED) requests,CAST(COALESCE(SUM(full_downloads),0) AS SIGNED) full_downloads,CAST(COALESCE(SUM(range_requests),0) AS SIGNED) range_requests,CAST(COALESCE(SUM(previews),0) AS SIGNED) previews,CAST(COALESCE(SUM(head_requests),0) AS SIGNED) head_requests,CAST(COALESCE(SUM(failed_streams),0) AS SIGNED) failed_streams,CAST(COALESCE(SUM(emitted_bytes),0) AS SIGNED) emitted_bytes";

static R2_CACHE:OnceLock<tokio::sync::Mutex<Option<(i64,Instant,Value)>>>=OnceLock::new();
fn u64v(value:&Value)->u64{value.as_u64().or_else(||value.as_str()?.parse().ok()).unwrap_or(0)}
async fn r2_analytics(app:&App,days:i64)->Value{
    let cache=R2_CACHE.get_or_init(||tokio::sync::Mutex::new(None));
    if let Some((cached_days,at,value))=&*cache.lock().await{
        if *cached_days==days&&at.elapsed()<Duration::from_secs(300){return value.clone();}
    }
    let outcome=r2_analytics_uncached(app,days).await.unwrap_or_else(|_|{
        tracing::warn!("Cloudflare R2 analytics query failed; details redacted");
        json!({"available":false,"message":"Cloudflare R2统计暂不可用，请稍后刷新"})
    });
    *cache.lock().await=Some((days,Instant::now(),outcome.clone()));outcome
}
async fn r2_analytics_uncached(app:&App,days:i64)->Result<Value>{
    let cfg=crate::pan_accounts::integration_config(app,"analytics").await?;
    if cfg["enabled"]!=true{return Ok(json!({"available":false,"message":"Cloudflare R2统计尚未启用"}));}
    let account=db::scalar(&cfg["accountId"]);let token=db::scalar(&cfg["apiToken"]);
    let buckets=cfg["bucketNames"].as_array().cloned().unwrap_or_default().into_iter().filter_map(|v|v.as_str().map(str::to_owned)).collect::<Vec<_>>();
    if account.len()!=32||token.is_empty()||buckets.is_empty(){return Ok(json!({"available":false,"message":"Cloudflare R2统计配置不完整"}));}
    let now=chrono::Utc::now();let from=now-chrono::Duration::days(days);
    let storage_from=now-chrono::Duration::hours(36);
    let query=r#"query RustPanR2($accountTag:String!,$operationsFilter:R2OperationsAdaptiveGroupsFilter_InputObject!,$storageFilter:R2StorageAdaptiveGroupsFilter_InputObject!){viewer{accounts(filter:{accountTag:$accountTag}){operations:r2OperationsAdaptiveGroups(limit:10000,filter:$operationsFilter,orderBy:[date_ASC]){dimensions{date bucketName actionType actionStatus responseStatusCode}sum{requests responseBytes}}storage:r2StorageAdaptiveGroups(limit:1000,filter:$storageFilter,orderBy:[datetime_DESC]){dimensions{bucketName datetime}max{metadataSize objectCount payloadSize uploadCount}}}}}"#;
    let payload=json!({"query":query,"variables":{"accountTag":account,"operationsFilter":{"datetime_geq":from.to_rfc3339(),"datetime_leq":now.to_rfc3339(),"bucketName_in":buckets},"storageFilter":{"datetime_geq":storage_from.to_rfc3339(),"datetime_leq":now.to_rfc3339(),"bucketName_in":buckets}}});
    let response=reqwest::Client::builder().connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|_|AppError::bad("R2统计客户端初始化失败"))?
        .post("https://api.cloudflare.com/client/v4/graphql").bearer_auth(token).json(&payload).send().await.map_err(|_|AppError::bad("R2统计连接失败"))?;
    if !response.status().is_success(){return Err(AppError::bad("R2统计服务返回错误"));}
    let raw=response.bytes().await.map_err(|_|AppError::bad("R2统计响应读取失败"))?;
    if raw.len()>1024*1024{return Err(AppError::bad("R2统计响应过大"));}
    let body:Value=serde_json::from_slice(&raw).map_err(|_|AppError::bad("R2统计响应无效"))?;
    if body["errors"].as_array().is_some_and(|v|!v.is_empty()){return Err(AppError::bad("R2统计查询失败"));}
    let data=&body["data"]["viewer"]["accounts"][0];
    let mut total_requests=0u64;let mut total_bytes=0u64;let mut reads=0u64;let mut ranges=0u64;let mut errors=0u64;
    let mut daily:BTreeMap<String,(u64,u64)>=BTreeMap::new();let mut per_bucket:BTreeMap<String,(u64,u64,u64,u64,u64)>=BTreeMap::new();
    for row in data["operations"].as_array().into_iter().flatten(){
        let d=&row["dimensions"];let requests=u64v(&row["sum"]["requests"]);let bytes=u64v(&row["sum"]["responseBytes"]);
        let day=db::scalar(&d["date"]);let bucket=db::scalar(&d["bucketName"]);let action=db::scalar(&d["actionType"]);let status=db::scalar(&d["actionStatus"]).to_ascii_lowercase();let code=u64v(&d["responseStatusCode"]);
        total_requests+=requests;total_bytes+=bytes;
        let read=action=="GetObject";let range=read&&code==206;let failed=status!="success"||code>=400;
        if read{reads+=requests;}if range{ranges+=requests;}if failed{errors+=requests;}
        let entry=daily.entry(day).or_default();entry.0+=requests;entry.1+=bytes;
        let entry=per_bucket.entry(bucket).or_default();entry.0+=requests;entry.1+=bytes;if read{entry.2+=requests;}if range{entry.3+=requests;}if failed{entry.4+=requests;}
    }
    let mut storage:BTreeMap<String,Value>=BTreeMap::new();
    for row in data["storage"].as_array().into_iter().flatten(){let name=db::scalar(&row["dimensions"]["bucketName"]);storage.entry(name).or_insert_with(||json!({"payloadBytes":u64v(&row["max"]["payloadSize"]),"metadataBytes":u64v(&row["max"]["metadataSize"]),"objectCount":u64v(&row["max"]["objectCount"]),"pendingMultipart":u64v(&row["max"]["uploadCount"]),"sampledAt":row["dimensions"]["datetime"]}));}
    let bucket_rows=per_bucket.into_iter().map(|(name,v)|{let stored=storage.remove(&name).unwrap_or(Value::Null);json!({"name":name,"requests":v.0,"responseBytes":v.1,"readRequests":v.2,"rangeRequests":v.3,"errors":v.4,"storage":stored})}).collect::<Vec<_>>();
    let daily_rows=daily.into_iter().map(|(day,v)|json!({"day":day,"requests":v.0,"responseBytes":v.1})).collect::<Vec<_>>();
    Ok(json!({"available":true,"days":days,"updatedAt":now.to_rfc3339(),"cacheSeconds":300,"requests":total_requests,"responseBytes":total_bytes,"readRequests":reads,"rangeRequests":ranges,"errors":errors,"buckets":bucket_rows,"daily":daily_rows,"definition":"Cloudflare R2实际响应字节与请求；为账户分桶汇总，不识别下载者"}))
}

pub async fn handle(app:&App,actor:&auth::Actor,i:&Input)->Result<Option<Response>>{
    if !["pan/statistics","pan/manage/traffic"].contains(&i.path.as_str()){return Ok(None);}
    if i.method!=Method::GET{return Err(AppError::missing());}
    let admin=i.path=="pan/manage/traffic";actor.require(if admin{"pan:manage:stats:view"}else{"pan:stats:view"})?;
    let days=i.s("days").parse::<i64>().unwrap_or(30).clamp(1,365);
    let filter=if admin{"day>=DATE_SUB(UTC_DATE(),INTERVAL ? DAY)"}else{"day>=DATE_SUB(UTC_DATE(),INTERVAL ? DAY) AND owner_id=?"};
    let mut args=vec![json!(days-1)];if !admin{args.push(json!(actor.id()));}
    let summary=db::one(&app.pool,&format!("SELECT {METRICS} FROM pan_access_daily WHERE {filter}"),&args).await?;
    let trend=db::rows(&app.pool,&format!("SELECT CAST(day AS CHAR) day,{METRICS} FROM pan_access_daily WHERE {filter} GROUP BY day ORDER BY day"),&args).await?;
    let filter=if admin{"1=1"}else{"user_id=?"};let args=if admin{vec![]}else{vec![json!(actor.id())]};
    let files=db::one(&app.pool,&format!("SELECT COUNT(*) total,CAST(COALESCE(SUM(byte_size),0) AS SIGNED) logical_bytes,CAST(COALESCE(SUM(deleted_at IS NOT NULL),0) AS SIGNED) trash_files,CAST(COALESCE(SUM(security_status='blocked'),0) AS SIGNED) blocked_files,CAST(COALESCE(SUM(visibility='public' AND deleted_at IS NULL),0) AS SIGNED) public_files FROM pan_files WHERE {filter}"),&args).await?;
    let types=db::rows(&app.pool,&format!("SELECT CASE WHEN extension IN('png','jpg','jpeg','gif','webp','svg') THEN '图片' WHEN extension IN('mp4','webm','mov','mkv') THEN '视频' WHEN extension IN('mp3','wav','ogg','m4a') THEN '音频' WHEN extension IN('pdf','doc','docx','xls','xlsx','ppt','pptx','txt','md') THEN '文档' WHEN extension IN('zip','rar','7z','gz','tar') THEN '压缩包' ELSE '其他' END category,COUNT(*) files,CAST(COALESCE(SUM(byte_size),0) AS SIGNED) bytes FROM pan_files WHERE {filter} AND deleted_at IS NULL GROUP BY category"),&args).await?;
    let file_filter=if admin{"d.day>=DATE_SUB(UTC_DATE(),INTERVAL ? DAY)"}else{"d.day>=DATE_SUB(UTC_DATE(),INTERVAL ? DAY) AND f.user_id=?"};
    let mut file_args=vec![json!(days-1)];if !admin{file_args.push(json!(actor.id()));}
    let file_traffic=db::rows(&app.pool,&format!("SELECT f.file_id,f.name,CAST(SUM(d.full_downloads) AS SIGNED) downloads,CAST(SUM(d.requests) AS SIGNED) requests,CAST(SUM(d.emitted_bytes) AS SIGNED) emitted_bytes FROM pan_access_daily d JOIN pan_files f ON f.file_id=d.file_id WHERE d.file_id<>'' AND {file_filter} GROUP BY f.file_id,f.name ORDER BY downloads DESC,requests DESC LIMIT 20"),&file_args).await?;
    let mut value=json!({"summary":summary,"trend":trend,"files":files,"types":types,"fileTraffic":file_traffic,"days":days,"timezone":"UTC","byteDefinition":"本站响应体字节；R2实际流量在Cloudflare汇总中单独统计","downloadDefinition":"下载次数按成功完整直传或成功签发R2跳转计数；Range、HEAD、失败或中断单列","eventRetentionDays":7,"dailyRetentionDays":365,"droppedEvents":DROPPED.load(Ordering::Relaxed)});
    if admin{
        let hours=i.s("hours").parse::<i64>().unwrap_or(24).clamp(1,168);
        value["windowHours"]=json!(hours);
        for(key,column)in[("ips","client_ip"),("sources","source_origin"),("urls","path")]{
            value[key]=json!(db::rows(&app.pool,&format!("SELECT {column} label,COUNT(*) requests,CAST(SUM(emitted_bytes) AS SIGNED) emitted_bytes FROM pan_access_event WHERE created_at>=DATE_SUB(NOW(),INTERVAL ? HOUR) GROUP BY {column} ORDER BY requests DESC LIMIT 20"),&[json!(hours)]).await?);
        }
        value["tasks"]=json!(db::rows(&app.pool,"SELECT status,COUNT(*) tasks FROM pan_offline_task GROUP BY status",&[]).await?);
        value["r2"]=r2_analytics(app,days.min(30)).await;
    }
    Ok(Some(Json(data(value)).into_response()))
}

#[cfg(test)]mod tests{use super::*;fn event(status:i32,complete:bool)->Event{Event{owner:1,file:"f".into(),kind:"download".into(),method:"GET".into(),path:"/d/f".into(),ip:"".into(),source:"".into(),status,bytes:0,complete,elapsed:0,at:chrono::Utc::now().naive_utc()}}#[test]fn path_passwords_and_asset_cardinality_are_removed(){assert_eq!(safe_path("/f/abc&secret"),"/f/abc");assert_eq!(safe_path("/admin/assets/private.js"),"/assets/*");}#[test]fn source_does_not_store_queries_or_passwords(){let mut h=axum::http::HeaderMap::new();h.insert(header::REFERER,"https://name:secret@example.com/path?token=secret".parse().unwrap());assert_eq!(source(&h),"https://example.com");}#[test]fn direct_and_r2_handoff_count_as_downloads(){assert!(counts_download(&event(200,true)));assert!(counts_download(&event(307,true)));assert!(!counts_download(&event(206,true)));assert!(!counts_download(&event(307,false)));}}
