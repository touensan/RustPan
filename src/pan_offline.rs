//! One durable worker; each redirect is resolved, checked and pinned before connection.
use crate::{App,AppError,Result,Input,auth,data,db,pan_accounts,pan_files};
use axum::{Json,body::Body,http::StatusCode,response::{IntoResponse,Response}};
use futures_util::StreamExt;
use serde_json::json;
use sqlx::FromRow;
use std::{net::{IpAddr,SocketAddr},time::Duration};

// Large anycast/CDN pools can legitimately publish hundreds of edge addresses.
// Keep the resolver bounded, but validate every returned address before pinning.
const MAX_PINNED_ADDRESSES:usize=512;

#[derive(FromRow)]
struct Task{task_id:String,user_id:i64,url_cipher:String,file_name:String,max_overage_cents:i64,upload_id:Option<String>,attempts:i32,lease_token:Option<String>}
fn bad_target()->AppError{AppError::bad("离线地址仅允许公网HTTP/HTTPS，不接受认证地址、内网或特殊网络地址")}
fn network_error()->AppError{AppError(StatusCode::BAD_GATEWAY,"远端连接或读取失败，可稍后重试".into())}
fn test_address(url:&reqwest::Url)->Option<SocketAddr>{
    if crate::env("RUOYI_TEST_MODE","false")!="true"||url.host_str()!=Some("offline.rustpan.invalid"){return None;}
    crate::env("RUSTPAN_OFFLINE_TEST_ADDRESS","").parse::<SocketAddr>().ok().filter(|a|a.ip().is_loopback()&&Some(a.port())==url.port_or_known_default())
}
fn public_ip(ip:IpAddr)->bool{
    match ip{
        IpAddr::V4(v)=>{let [a,b,c,_]=v.octets();!(a==0||a==10||a==127||a>=224||a==169&&b==254||a==172&&(16..=31).contains(&b)||a==192&&b==168||a==100&&(64..=127).contains(&b)||a==192&&b==0||a==192&&b==2||a==198&&(b==18||b==19||b==51&&c==100)||a==203&&b==0&&c==113||a==192&&b==88&&c==99)},
        IpAddr::V6(v)=>{let s=v.segments();s[0]&0xe000==0x2000&&s[0]!=0x2002&&!(s[0]==0x2001&&(s[1]<0x0200||s[1]==0x0db8))&&!(s[0]==0x3fff&&s[1]<0x1000)},
    }
}
fn safe_addresses(addresses:&[SocketAddr],testing:bool)->bool{
    !addresses.is_empty()&&addresses.len()<=MAX_PINNED_ADDRESSES&&(testing||addresses.iter().all(|a|public_ip(a.ip())))
}
fn parse_url(raw:&str)->Result<reqwest::Url>{
    if raw.len()>4096{return Err(bad_target());}
    let mut url=reqwest::Url::parse(raw).map_err(|_|bad_target())?;
    if !matches!(url.scheme(),"http"|"https")||!url.username().is_empty()||url.password().is_some()||(!matches!(url.port_or_known_default(),Some(80|443))&&test_address(&url).is_none()){return Err(bad_target());}
    let host=url.host_str().ok_or_else(bad_target)?;
    if host.len()>253||host.ends_with('.')||host=="localhost"||host.ends_with(".localhost")||host.ends_with(".local")||host.ends_with(".internal"){return Err(bad_target());}
    if let Ok(ip)=host.trim_matches(['[',']']).parse::<IpAddr>(){if !public_ip(ip){return Err(bad_target());}}
    url.set_fragment(None);Ok(url)
}
pub(crate) async fn pinned_client(url:&reqwest::Url)->Result<reqwest::Client>{
    let host=url.host_str().ok_or_else(bad_target)?.trim_matches(['[',']']);let port=url.port_or_known_default().ok_or_else(bad_target)?;
    // Deterministic test origin is unavailable unless both explicit test flags are present.
    let test_address=test_address(url);
    let testing=test_address.is_some();
    let addresses=if let Some(address)=test_address{vec![address]}else{tokio::time::timeout(Duration::from_secs(5),tokio::net::lookup_host((host,port))).await.map_err(|_|network_error())?.map_err(|_|network_error())?.take(MAX_PINNED_ADDRESSES+1).collect::<Vec<_>>()};
    if !safe_addresses(&addresses,testing){return Err(bad_target());}
    reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(30)).timeout(Duration::from_secs(1200)).resolve_to_addrs(host,&addresses).build().map_err(|_|network_error())
}
fn safe_name(value: &str) -> Option<String> {
    let name = value.trim();
    if name.is_empty() || matches!(name, "." | "..") || name.chars().count() > 180
        || name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) {
        return None;
    }
    if let Some((_, ext)) = name.rsplit_once('.') {
        if ext.len() > 24 || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) { return None; }
    }
    Some(name.to_string())
}

fn disposition_name(header: &str) -> Option<String> {
    let mut plain = None;
    let mut quoted = false;
    let mut escaped = false;
    for part in header.split(|c| {
        if escaped { escaped = false; return false; }
        if quoted && c == '\\' { escaped = true; }
        if c == '"' { quoted = !quoted; }
        c == ';' && !quoted
    }).skip(1) {
        let Some((key, raw)) = part.split_once('=') else { continue };
        let raw = raw.trim().trim_matches('"');
        if key.trim().eq_ignore_ascii_case("filename*") {
            let mut fields = raw.splitn(3, '\'');
            let charset = fields.next()?;
            fields.next();
            if let Some(encoded) = fields.next().filter(|_| charset.eq_ignore_ascii_case("utf-8")) {
                if let Ok(value) = percent_encoding::percent_decode_str(encoded).decode_utf8() {
                    if let Some(name) = safe_name(&value) { return Some(name); }
                }
            }
        } else if key.trim().eq_ignore_ascii_case("filename") {
            plain = safe_name(raw);
        }
    }
    plain
}

fn url_name(url: &reqwest::Url) -> Option<String> {
    for (key, value) in url.query_pairs() {
        match key.to_ascii_lowercase().as_str() {
            "response-content-disposition" => if let Some(name) = disposition_name(&value) { return Some(name); },
            "filename" | "file_name" | "name" | "file" | "download" => if value.contains('.') {
                if let Some(name) = safe_name(&value) { return Some(name); }
            },
            _ => {}
        }
    }
    let leaf = url.path_segments()?.next_back()?;
    let value = percent_encoding::percent_decode_str(leaf).decode_utf8().ok()?;
    safe_name(&value).filter(|n| n.contains('.'))
}

fn response_name(response: &reqwest::Response) -> Option<String> {
    response.headers().get("content-disposition")
        .and_then(|v| std::str::from_utf8(v.as_bytes()).ok())
        .and_then(disposition_name)
        .or_else(|| url_name(response.url()))
}

async fn fetch(raw:&str,head:bool)->Result<reqwest::Response>{
    let mut url=parse_url(raw)?;
    for redirect in 0..=5{
        let client=pinned_client(&url).await?;
        let request=if head {client.head(url.clone())} else {client.get(url.clone())};
        let response=request.header("Accept-Encoding","identity").header("User-Agent","RustPan-Offline/1.0").send().await.map_err(|_|network_error())?;
        if response.status().is_redirection(){
            if redirect==5{return Err(AppError::bad("远端重定向超过5次"));}
            let location=response.headers().get("location").and_then(|v|v.to_str().ok()).ok_or_else(network_error)?;
            let target=url.join(location).map_err(|_|bad_target())?;let next=parse_url(target.as_str())?;
            if url.scheme()=="https"&&next.scheme()!="https"{return Err(bad_target());}url=next;continue;
        }
        if response.status()!=StatusCode::OK{return Err(network_error());}
        if response.headers().get("content-encoding").is_some_and(|v|v!="identity"){return Err(AppError::bad("远端必须返回原始文件字节，暂不接收压缩传输"));}
        return Ok(response);
    }
    Err(network_error())
}
async fn active(app:&App,task:&Task)->Result<()>{
    let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_offline_task WHERE task_id=? AND status='processing' AND lease_token=? AND lease_until>NOW()")
        .bind(&task.task_id).bind(&task.lease_token).fetch_one(&app.pool).await?;
    if count!=1{return Err(AppError(StatusCode::CONFLICT,"离线任务已取消或租约已失效".into()));}Ok(())
}
async fn close_upload(app:&App,task:&Task){
    if let Some(id)=&task.upload_id{
        // Cancellation only releases this recorded user's session, including after disable.
        if let Ok(mut actor)=auth::actor_for_user(app,task.user_id).await{actor.api_credential=false;let _=pan_files::cancel_owned(app,&actor,id).await;}
        else{let _=pan_files::cancel_task_upload(app,task.user_id,id).await;}
    }
}
async fn run_task(app:&App,task:&mut Task)->Result<String>{
    let actor=auth::actor_for_user(app,task.user_id).await?;actor.require("pan:offline:create")?;actor.require("pan:file:upload")?;pan_accounts::require_bound_email(app,&actor).await?;
    if let Some(id)=&task.upload_id{
        let previous=pan_files::query_owned(app,&actor,id).await?;
        if previous.status=="completed"{return previous.file_id.ok_or_else(network_error);}
        pan_files::cancel_owned(app,&actor,id).await?;
        sqlx::query("UPDATE pan_offline_task SET upload_id=NULL,received_bytes=0 WHERE task_id=? AND lease_token=? AND status='processing'").bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?;task.upload_id=None;
    }
    if task.attempts>3{return Err(AppError::bad("中断恢复次数已达上限，请检查源站后重试"));}
    active(app,task).await?;
    let value=pan_accounts::unseal(app,&format!("pan.offline.{}",task.task_id),&task.url_cipher)?;
    let raw=value.as_str().ok_or_else(network_error)?;
    let response=fetch(raw,false).await?;
    if raw.ends_with("#rustpan-auto-name") {
        if let Some(name)=response_name(&response) { task.file_name=name; }
    }
    let effective=crate::pan_billing::effective(app,actor.id()).await?;
    let global=crate::env("RUSTPAN_MAX_FILE_BYTES","1073741824").parse::<i64>().unwrap_or(1024*1024*1024).clamp(1,8*1024*1024*1024);
    let mut max=if effective.max_file_bytes>0{global.min(effective.max_file_bytes)}else{global};
    if effective.max_storage_bytes>0&&(!effective.paid||effective.overage_cents_per_gib<=0){let used:Option<(i64,i64)>=sqlx::query_as("SELECT used_bytes,reserved_bytes FROM pan_user_storage WHERE user_id=?").bind(actor.id()).fetch_optional(&app.pool).await?;let(used,reserved)=used.unwrap_or((0,0));max=max.min(effective.max_storage_bytes.saturating_sub(used).saturating_sub(reserved));}
    if max<=0{return Err(AppError::bad("账号没有足够可用空间"));}
    let declared=response.content_length();
    if declared.is_some_and(|n|n==0||n>max as u64){return Err(AppError::bad("远端文件为空或超过单文件额度"));}
    let reserved=declared.map(|n|n as i64).unwrap_or(max);
    let upload=pan_files::begin_owned_budget(app,&actor,&task.file_name,reserved,task.max_overage_cents).await?;task.upload_id=Some(upload.upload_id.clone());
    let attached=sqlx::query("UPDATE pan_offline_task SET file_name=?,upload_id=?,expected_bytes=?,received_bytes=0 WHERE task_id=? AND status='processing' AND lease_token=? AND lease_until>NOW()")
        .bind(&task.file_name).bind(&upload.upload_id).bind(reserved).bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?.rows_affected();
    if attached!=1{pan_files::cancel_owned(app,&actor,&upload.upload_id).await?;return Err(AppError(StatusCode::CONFLICT,"任务已取消".into()));}
    let mut stream=response.bytes_stream();let mut buffer=Vec::with_capacity(upload.chunk_bytes as usize);let mut actual=0_i64;let mut index=0;let mut progress=std::time::Instant::now();
    while let Some(chunk)=stream.next().await{
        let bytes=chunk.map_err(|_|network_error())?;actual=actual.checked_add(bytes.len()as i64).ok_or_else(network_error)?;
        if actual>reserved{return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"远端实际字节超过申报大小或额度".into()));}
        if progress.elapsed()>=Duration::from_secs(1){
            active(app,task).await?;
            sqlx::query("UPDATE pan_offline_task SET received_bytes=? WHERE task_id=? AND lease_token=? AND status='processing'").bind(actual).bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?;
            progress=std::time::Instant::now();
        }
        let mut offset=0;while offset<bytes.len(){let n=(upload.chunk_bytes as usize-buffer.len()).min(bytes.len()-offset);buffer.extend_from_slice(&bytes[offset..offset+n]);offset+=n;
            if buffer.len()==upload.chunk_bytes as usize{pan_files::part_owned(app,&actor,&upload.upload_id,index,Body::from(std::mem::take(&mut buffer))).await?;index+=1;buffer=Vec::with_capacity(upload.chunk_bytes as usize);}
        }
    }
    if actual<=0||declared.is_some_and(|n|n!=actual as u64){return Err(network_error());}
    active(app,task).await?;
    sqlx::query("UPDATE pan_offline_task SET expected_bytes=?,received_bytes=? WHERE task_id=? AND lease_token=? AND status='processing'").bind(actual).bind(actual).bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?;
    pan_files::shrink_owned(app,&actor,&upload.upload_id,actual).await?;
    if !buffer.is_empty(){pan_files::part_owned(app,&actor,&upload.upload_id,index,Body::from(buffer)).await?;}
    let value=pan_files::finish_owned(app,&actor,&upload.upload_id).await?;
    value["fileId"].as_str().map(str::to_owned).ok_or_else(network_error)
}
async fn claim(app:&App)->Result<Option<Task>>{
    let mut tx=app.pool.begin().await?;
    sqlx::query("SELECT lock_id FROM pan_offline_lock WHERE lock_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
    let existing:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_offline_task WHERE status='processing' AND lease_until>NOW()").fetch_one(&mut *tx).await?;
    if existing>0{tx.commit().await?;return Ok(None);}
    let task:Option<Task>=sqlx::query_as("SELECT task_id,user_id,url_cipher,file_name,max_overage_cents,upload_id,attempts,lease_token FROM pan_offline_task WHERE (status='queued' AND available_at<=NOW()) OR (status='processing' AND lease_until<NOW()) ORDER BY created_at,task_id LIMIT 1 FOR UPDATE").fetch_optional(&mut *tx).await?;
    let Some(mut task)=task else{tx.commit().await?;return Ok(None)};
    let lease=auth::random_hex(16);
    sqlx::query("UPDATE pan_offline_task SET status='processing',attempts=attempts+1,lease_token=?,lease_until=DATE_ADD(NOW(),INTERVAL 30 MINUTE),last_error='' WHERE task_id=?").bind(&lease).bind(&task.task_id).execute(&mut *tx).await?;
    tx.commit().await?;task.attempts+=1;task.lease_token=Some(lease);Ok(Some(task))
}
pub async fn run_once(app:&App)->Result<bool>{
    let Some(mut task)=claim(app).await? else{return Ok(false)};
    let outcome=tokio::select! {
        value=tokio::time::timeout(Duration::from_secs(1200),run_task(app,&mut task))=>Some(value),
        _=crate::drain::handoff()=>None,
    };
    let Some(outcome)=outcome else {
        // run_task reconciles the attached upload before creating another.
        sqlx::query("UPDATE pan_offline_task SET status=IF(status='processing','queued',status),attempts=IF(attempts>0,attempts-1,0),available_at=NOW(),lease_token=NULL,lease_until=NULL WHERE task_id=? AND lease_token=? AND status IN ('processing','canceled')")
            .bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?;
        return Ok(true)
    };
    let result=outcome.unwrap_or_else(|_|Err(AppError(StatusCode::GATEWAY_TIMEOUT,"离线任务超过20分钟，可稍后重试".into())));
    match result{
        Ok(id)=>{sqlx::query("UPDATE pan_offline_task SET status='completed',file_id=?,url_cipher='',lease_token=NULL,lease_until=NULL WHERE task_id=? AND lease_token=? AND status='processing'").bind(id).bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?;},
        Err(error)=>{close_upload(app,&task).await;let retry=task.attempts<3&&matches!(error.0,StatusCode::BAD_GATEWAY|StatusCode::GATEWAY_TIMEOUT|StatusCode::SERVICE_UNAVAILABLE);
            sqlx::query("UPDATE pan_offline_task SET status=?,last_error=?,available_at=DATE_ADD(NOW(),INTERVAL ? SECOND),lease_token=NULL,lease_until=NULL WHERE task_id=? AND lease_token=? AND status='processing'")
                .bind(if retry{"queued"}else{"failed"}).bind(error.1.chars().take(250).collect::<String>()).bind(30*task.attempts).bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?;
        }
    };
    sqlx::query("UPDATE pan_offline_task SET lease_token=NULL,lease_until=NULL WHERE task_id=? AND lease_token=? AND status='canceled'").bind(&task.task_id).bind(&task.lease_token).execute(&app.pool).await?;
    Ok(true)
}
pub fn start(app:App){crate::drain::spawn(async move{let mut timer=tokio::time::interval(Duration::from_secs(3));while crate::drain::tick(&mut timer).await {if let Err(error)=run_once(&app).await{tracing::warn!(status=%error.0,"offline worker attempt failed");}let _=sqlx::query("DELETE FROM pan_offline_task WHERE status IN('completed','canceled','failed') AND updated_at<DATE_SUB(NOW(),INTERVAL 90 DAY) AND (lease_until IS NULL OR lease_until<NOW()) LIMIT 200").execute(&app.pool).await;}});}
// Creation and retry both hold the queue lock until the transaction commits.
async fn check_queue_capacity(tx: &mut sqlx::Transaction<'_, sqlx::MySql>) -> Result<()> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pan_offline_task WHERE status IN('queued','processing')")
        .fetch_one(&mut **tx).await?;
    if count >= 100 {
        return Err(AppError(StatusCode::TOO_MANY_REQUESTS, "全站离线队列已满，请稍后重试".into()));
    }
    Ok(())
}

pub async fn handle(app:&App,actor:&auth::Actor,i:&Input)->Result<Option<Response>>{
    if !i.path.starts_with("pan/offline"){return Ok(None);}
    actor.require("pan:offline:list")?;
    let value=match(i.method.as_str(),i.path.as_str()){
        ("GET","pan/offline")=>{let page=i.s("pageNum").parse::<i64>().unwrap_or(1).clamp(1,10000);let limit=i.s("pageSize").parse::<i64>().unwrap_or(10).clamp(1,100);
            let rows=db::rows(&app.pool,"SELECT task_id,source_host,file_name,status,expected_bytes,received_bytes,file_id,attempts,last_error,created_at,updated_at FROM pan_offline_task WHERE user_id=? ORDER BY created_at DESC,task_id DESC LIMIT ? OFFSET ?",&[json!(actor.id()),json!(limit),json!((page-1)*limit)]).await?;
            let count=db::one(&app.pool,"SELECT COUNT(*) total FROM pan_offline_task WHERE user_id=?",&[json!(actor.id())]).await?;json!({"code":200,"rows":rows,"total":count["total"]})
        },
        ("POST","pan/offline/name")=>{
            actor.require("pan:offline:create")?;
            actor.require("pan:file:upload")?;
            pan_accounts::require_bound_email(app,actor).await?;
            app.gates.lock().unwrap().rate(format!("pan:offline:name:{}",actor.id()),60)?;
            let url=parse_url(&i.s("url"))?;
            let preview=tokio::time::timeout(Duration::from_secs(5),fetch(url.as_str(),true)).await;
            let name=match preview {Ok(Ok(response))=>response_name(&response),_=>None};
            data(json!({"name":name.or_else(||url_name(&url))}))
        },
        ("POST","pan/offline")=>{
            actor.require("pan:offline:create")?;actor.require("pan:file:upload")?;
            app.gates.lock().unwrap().rate(format!("pan:offline:create:{}",actor.id()),60)?;
            let mut url=parse_url(&i.s("url"))?;
            let id=auth::random_hex(16);
            let mut name=i.s("name");
            let auto=name.trim().is_empty() || i.body["autoName"].as_bool()==Some(true);
            if auto {
                // parse_url removes all caller fragments. Keep the mode inside the sealed URL
                // so older workers can still fetch queued tasks after rollback.
                url.set_fragment(Some("rustpan-auto-name"));
                name=safe_name(&name).or_else(||url_name(&url)).unwrap_or_else(||"下载文件".into());
            }
            let budget=i.body["maxOverageCents"].as_i64().unwrap_or(0);
            if !i.body["maxOverageCents"].is_null()&&!i.body["maxOverageCents"].is_i64(){return Err(AppError::bad("超额费用上限必须是整数分"));}
            if !(0..=1_000_000).contains(&budget){return Err(AppError::bad("本次超额费用上限必须是0至1000000整数分"));}
            if name.is_empty()||name.chars().count()>180||name.contains(['\n','\r','\0','/','\\']){return Err(AppError::bad("请填写不带路径的文件名（含扩展名）"));}
            let request_key=i.s("requestKey");if request_key.is_empty()||request_key.len()>64||!request_key.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'){return Err(AppError::bad("请提供1至64位唯一requestKey"));}
            let mut tx=app.pool.begin().await?;sqlx::query("SELECT lock_id FROM pan_offline_lock WHERE lock_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
            let request_hash=auth::token_hash(&format!("{}:{}:{}:{}",hex::encode(app.key),url,name,budget));
            let previous:Option<(String,String)>=sqlx::query_as("SELECT task_id,request_hash FROM pan_offline_task WHERE user_id=? AND request_key=?").bind(actor.id()).bind(&request_key).fetch_optional(&mut *tx).await?;
            if let Some((previous,old_hash))=previous{if old_hash!=request_hash{return Err(AppError(StatusCode::CONFLICT,"同一requestKey不能对应不同任务".into()));}tx.commit().await?;return Ok(Some(Json(data(json!({"taskId":previous,"replayed":true}))).into_response()));}
            check_queue_capacity(&mut tx).await?;
            let cipher=pan_accounts::seal(app,&format!("pan.offline.{id}"),&json!(url.as_str()))?;
            sqlx::query("INSERT INTO pan_offline_task(task_id,user_id,request_key,request_hash,url_cipher,source_host,file_name,max_overage_cents) VALUES(?,?,?,?,?,?,?,?)").bind(&id).bind(actor.id()).bind(request_key).bind(request_hash).bind(cipher).bind(url.host_str().unwrap()).bind(name).bind(budget).execute(&mut *tx).await?;
            tx.commit().await?;data(json!({"taskId":id,"status":"queued"}))
        },
        ("POST","pan/offline/action")=>{
            actor.require("pan:offline:edit")?;let id=i.s("taskId");let action=i.s("action");
            let row=db::one(&app.pool,"SELECT status,upload_id,url_cipher FROM pan_offline_task WHERE task_id=? AND user_id=?",&[json!(id),json!(actor.id())]).await?;if row.is_null(){return Err(AppError::missing());}
            match action.as_str(){
                "cancel"=>{
                    if let Some(upload)=row["uploadId"].as_str(){pan_files::cancel_owned(app,actor,upload).await?;
                        let completed:Option<String>=sqlx::query_scalar("SELECT completed_file_id FROM pan_upload_sessions WHERE upload_id=? AND user_id=? AND status='completed'").bind(upload).bind(actor.id()).fetch_optional(&app.pool).await?.flatten();
                        if let Some(file)=completed{sqlx::query("UPDATE pan_offline_task SET status='completed',file_id=?,url_cipher='',lease_token=NULL,lease_until=NULL WHERE task_id=? AND user_id=?").bind(file).bind(&id).bind(actor.id()).execute(&app.pool).await?;return Ok(Some(Json(data(json!({"status":"completed","message":"文件已完成保存"}))).into_response()));}}
                    sqlx::query("UPDATE pan_offline_task SET status='canceled',url_cipher='' WHERE task_id=? AND user_id=? AND status IN('queued','processing','failed')").bind(&id).bind(actor.id()).execute(&app.pool).await?;
                },
                "retry"=>{
                    let mut tx=app.pool.begin().await?;sqlx::query("SELECT lock_id FROM pan_offline_lock WHERE lock_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
                    check_queue_capacity(&mut tx).await?;
                    let changed=sqlx::query("UPDATE pan_offline_task SET status='queued',attempts=0,available_at=NOW(),last_error='' WHERE task_id=? AND user_id=? AND status='failed' AND url_cipher<>''").bind(&id).bind(actor.id()).execute(&mut *tx).await?.rows_affected();
                    if changed!=1{return Err(AppError::bad("只有失败任务可重试"));}tx.commit().await?;
                },
                "delete"=>{let changed=sqlx::query("DELETE FROM pan_offline_task WHERE task_id=? AND user_id=? AND status IN('completed','canceled','failed') AND (lease_until IS NULL OR lease_until<NOW())").bind(id).bind(actor.id()).execute(&app.pool).await?.rows_affected();if changed!=1{return Err(AppError::bad("请先取消并等待任务退出后删除"));}},
                _=>return Err(AppError::bad("未知离线任务操作")),
            };data(json!({"handled":true}))
        },
        _=>return Err(AppError::missing()),
    };Ok(Some(Json(value).into_response()))
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn blocks_special_networks_and_ipv6_tunnels(){for ip in["127.0.0.1","10.0.0.1","100.64.0.1","169.254.169.254","172.31.1.1","192.168.1.1","198.18.0.1","192.0.2.1","224.1.2.3","::1","::ffff:127.0.0.1","64:ff9b::a00:1","2002:7f00::1","2001:db8::1","fc00::1","fe80::1"]{assert!(!public_ip(ip.parse().unwrap()),"{ip}");}assert!(public_ip("1.1.1.1".parse().unwrap()));assert!(public_ip("2606:4700::1111".parse().unwrap()));}
    #[test]fn accepts_large_public_cdn_pools_but_rejects_mixed_or_unbounded_sets(){let large=(0..300).map(|n|SocketAddr::from(([11,(n/256)as u8,(n%256)as u8,1],443))).collect::<Vec<_>>();assert!(safe_addresses(&large,false));let mut mixed=large.clone();mixed.push(SocketAddr::from(([127,0,0,1],443)));assert!(!safe_addresses(&mixed,false));let oversized=vec![SocketAddr::from(([1,1,1,1],443));MAX_PINNED_ADDRESSES+1];assert!(!safe_addresses(&oversized,false));}
    #[test]fn url_canonicalization_rejects_obfuscated_local_hosts(){for url in["file:///etc/passwd","ftp://example.com/a","http://2130706433/a","http://0x7f000001/a","https://user:pass@example.com/a","https://[::1]/","https://example.com:8443/a","http://localhost/a"]{assert!(parse_url(url).is_err(),"{url}");}assert!(parse_url("https://example.com/file.txt?sig=value").is_ok());}
}
