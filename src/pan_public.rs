//! Public links use logical identities and revocable grants, never object paths.
use crate::{App, AppError, Result, auth, data, db, extra, pan_accounts, pan_files::{self, FileAccess, FilePurpose}, pan_storage};
use crate::pan_moderation::mask_public_text;
use axum::{Json, Router, extract::{ConnectInfo, Path, Query, State}, http::{HeaderMap, HeaderValue, Method, StatusCode, header}, response::{Html, IntoResponse, Redirect, Response}, routing::{get, post}};
use serde::Deserialize;

use serde_json::{Value, json};
use sqlx::{FromRow, MySql, QueryBuilder};
use std::{collections::HashMap, net::SocketAddr, time::Duration};

const PUBLIC_LANGUAGES: &[(&str,&str)] = &[
    ("zh","zh-CN"),("zh-tw","zh-TW"),("en","en-US"),("ko","ko-KR"),("jp","ja-JP"),("fr","fr-FR"),("it","it-IT"),("de","de-DE"),("ru","ru-RU"),("pt","pt-PT"),("es","es-ES"),("ar","ar"),("sv","sv-SE"),("tr","tr-TR"),("uk","uk-UA"),("vi","vi-VN"),("af","af-ZA"),("sq","sq-AL"),("am","am-ET"),("az","az-AZ"),("bn","bn-BD"),("bs","bs-BA"),("bg","bg-BG"),("my","my-MM"),("ca","ca-ES"),("hr","hr-HR"),("cs","cs-CZ"),("da","da-DK"),("nl","nl-NL"),("et","et-EE"),("fil","fil-PH"),("fi","fi-FI"),("el","el-GR"),("gu","gu-IN"),("ht","ht-HT"),("he","he-IL"),("hi","hi-IN"),("hu","hu-HU"),("is","is-IS"),("id","id-ID"),("ga","ga-IE"),("kn","kn-IN"),("km","km-KH"),("lo","lo-LA"),("lv","lv-LV"),("lt","lt-LT"),("mg","mg-MG"),("ms","ms-MY"),("ml","ml-IN"),("mr","mr-IN"),("mt","mt-MT"),("ne","ne-NP"),("no","nb-NO"),("or","or-IN"),("fa","fa-IR"),("pl","pl-PL"),("pa","pa-IN"),("ro","ro-RO"),("sk","sk-SK"),("sl","sl-SI"),("sw","sw-KE"),("th","th-TH"),("ta","ta-IN"),("te","te-IN"),("ur","ur-PK"),("cy","cy-GB")
];
pub(crate) fn public_language(key:&str)->Option<&'static str>{PUBLIC_LANGUAGES.iter().find_map(|(candidate,html)|(*candidate==key).then_some(*html))}

const COLUMNS: &str = "f.file_id,f.user_id,f.principal,f.object_id,f.name,f.extension,f.byte_size,f.visibility,f.security_status,o.sha256,o.md5,o.storage_pool,f.upload_ip,f.upload_ip_location,o.object_path,f.deleted_at,f.created_at,f.updated_at";
#[derive(FromRow)]
struct Policy { password_hash: Option<String>, access_version: i64, price_cents: i64 }
#[derive(FromRow)]
struct Grant { purpose: String, session_hash: Option<String>, paid_guest_hash: Option<String> }
#[derive(FromRow)]
struct PublicSummary { file_id:String,object_id:i64,name:String,extension:String,byte_size:i64,created_at:chrono::NaiveDateTime,password_required:i64,price_cents:i64,security_status:String,upload_ip:Option<String>,upload_ip_location:String }

pub fn api_router() -> Router<App> {
    Router::new()
        .route("/pan/public/home", get(home))
        .route("/pan/public/translations", post(translations))
        .route("/pan/public/upload-policy", get(upload_policy))
        .route("/pan/public/files/{id}", get(metadata))
        .route("/pan/public/files/{id}/unlock", post(unlock))
        .route("/pan/files/{id}/link", get(link_info).put(update_link))
        .route("/pan/files/{id}/stream-token", post(stream_token))
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct TranslationInput{language:String,context:Option<String>,texts:Vec<String>}
async fn translations(State(app):State<App>,ConnectInfo(peer):ConnectInfo<SocketAddr>,headers:HeaderMap,Json(input):Json<TranslationInput>)->Result<Json<Value>>{
    app.gates.lock().unwrap().rate(format!("pan:translate:{}",crate::request_context::client_ip(peer,&headers)),60)?;
    let context=input.context.unwrap_or_else(||"public_file".into()).chars().filter(|c|c.is_ascii_alphanumeric()||*c=='_').take(48).collect::<String>();
    let values=crate::pan_moderation::translate_texts(&app,&input.language,&context,&input.texts).await?;
    let values = values.iter().map(|text| mask_public_text(text)).collect::<Vec<_>>();
    Ok(Json(data(json!({"translations":values}))))
}
pub fn router() -> Router<App> {
    let mut r=Router::new().route("/",get(portal)).route("/upload",get(portal)).route("/api-docs",get(portal)).route("/about",get(portal)).route("/robots.txt",get(robots)).route("/sitemap.xml",get(sitemap));
    r = r.route("/__rustpan-regional-report", axum::routing::post(crate::pan_regional::report));
    for (key,_) in PUBLIC_LANGUAGES.iter().filter(|(key,_)|*key!="zh"){
        let prefix=format!("/{key}");
        for suffix in ["","/","/upload","/api-docs","/about","/pay/return"]{r=r.route(&format!("{prefix}{suffix}"),get(localized_portal));}
        for suffix in ["f/{id}","player/{id}","s/{id}"]{r=r.route(&format!("{prefix}/{suffix}"),get(localized_portal));}
    }
    for path in ["/pay/return","/pan/pay/return"] {r=r.route(path,get(payment_page));}
    for path in ["/pan", "/pan/", "/index.php", "/pan/index.php", "/pan/list"] {r=r.route(path,get(||async{Redirect::temporary("/")}));}
    for path in ["/upload.php","/pan/upload.php","/pan/upload"] {r=r.route(path,get(||async{Redirect::temporary("/admin/pan/files")}));}
    for prefix in ["", "/pan"] {
        r=r.route(&format!("{prefix}/f/{{id}}"),get(detail_page));
        r=r.route(&format!("{prefix}/player/{{id}}"),get(detail_page));
        for kind in ["d","v","o"] {
            r=r.route(&format!("{prefix}/{kind}/{{id}}"),get(content).options(options));
        }
        for legacy in ["file.php","down.php","view.php","player.php"] {
            r=r.route(&format!("{prefix}/{legacy}"),get(legacy_content).options(options));
            r=r.route(&format!("{prefix}/{legacy}/{{*name}}"),get(legacy_content).options(options));
        }
    }
    r
}
fn valid_id(id: &str) -> Result<()> {
    if !(32..=64).contains(&id.len()) || !id.bytes().all(|c|c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {return Err(AppError::missing());}
    Ok(())
}
async fn file(app:&App,id:&str)->Result<FileAccess>{
    valid_id(id)?;
    let direct=sqlx::query_as::<_,FileAccess>(&format!("SELECT {COLUMNS} FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=?"))
        .bind(id).fetch_optional(&app.pool).await?;
    if let Some(row)=direct{return Ok(row);}
    sqlx::query_as::<_,FileAccess>(&format!("SELECT {COLUMNS} FROM pan_file_alias a JOIN pan_files f ON f.file_id=a.file_id JOIN pan_objects o ON o.object_id=f.object_id WHERE a.alias=?"))
        .bind(id).fetch_optional(&app.pool).await?.ok_or_else(AppError::missing)
}
fn legacy_parts(raw:&str)->Result<(String,Option<String>)>{
    let (name,password)=raw.split_once('&').map(|(n,p)|(n,Some(p.to_owned()))).unwrap_or((raw,None));
    let id=name.split('.').next().unwrap_or("").to_ascii_lowercase();valid_id(&id)?;
    Ok((id,password))
}
async fn policy(app:&App,id:&str)->Result<Policy>{
    Ok(sqlx::query_as::<_,Policy>("SELECT password_hash,access_version,price_cents FROM pan_file_access WHERE file_id=?")
        .bind(id).fetch_optional(&app.pool).await?.unwrap_or(Policy{password_hash:None,access_version:1,price_cents:0}))
}
// Public file reads can use a valid owner session, but a stale browser
// login must still take the ordinary guest path through all file checks.
async fn optional_actor(app: &App, headers: &mut HeaderMap) -> Result<Option<auth::Actor>> {
    if !headers.contains_key(header::AUTHORIZATION) {
        return Ok(None);
    }
    match auth::actor(app, headers).await {
        Ok(actor) => Ok(Some(actor)),
        Err(AppError(StatusCode::UNAUTHORIZED, _)) => {
            // Office grants below must never bind to a rejected session.
            headers.remove(header::AUTHORIZATION);
            Ok(None)
        }
        Err(error) => Err(error),
    }
}
fn visible(file:&FileAccess,privileged:bool)->Result<()> {
    if file.deleted_at.is_some(){return Err(AppError(StatusCode::GONE,"文件已删除".into()));}
    if !privileged && !matches!(file.visibility.as_str(),"public"|"hidden"){return Err(AppError::missing());}
    pan_files::ensure_content_allowed(file)
}
fn metadata_visible(file:&FileAccess)->Result<()> {
    if file.deleted_at.is_some(){return Err(AppError(StatusCode::GONE,"文件已删除".into()));}
    if !matches!(file.visibility.as_str(),"public"|"hidden"){return Err(AppError::missing());}
    Ok(())
}
fn grant_cookie(headers:&HeaderMap,id:&str)->Option<String>{
    let key=format!("pan_file_{id}=");
    headers.get(header::COOKIE)?.to_str().ok()?.split(';').map(str::trim)
        .find_map(|c|c.strip_prefix(&key).map(str::to_owned))
}

async fn grant(app:&App,file:&FileAccess,p:&Policy,headers:&HeaderMap,query:&HashMap<String,String>)->Result<Option<Grant>>{
    let Some(token)=query.get("access").cloned().or_else(||grant_cookie(headers,&file.file_id)) else{return Ok(None)};
    if token.len()!=64 || !token.bytes().all(|c|c.is_ascii_hexdigit()){return Err(AppError::forbidden());}
    let record=sqlx::query_as::<_,Grant>("SELECT purpose,session_hash,paid_guest_hash FROM pan_file_grant WHERE token_hash=? AND file_id=? AND access_version=? AND expires_at>NOW()")
        .bind(auth::token_hash(&token)).bind(&file.file_id).bind(p.access_version).fetch_optional(&app.pool).await?;
    Ok(record)
}
/// Every content exit preserves visibility, moderation, passwords and paid access.
pub(crate) async fn authorize_content_for_actor(app:&App,id:&str,headers:&HeaderMap,query:&HashMap<String,String>,preview:bool,actor:Option<auth::Actor>)->Result<FileAccess>{
    authorize_content_policy(app,id,headers,query,preview,actor,None).await
}
pub(crate) async fn authorize_content_for_share(app:&App,id:&str,headers:&HeaderMap,query:&HashMap<String,String>,preview:bool,actor:Option<auth::Actor>,context:&crate::pan_paid::SharePurchaseContext)->Result<FileAccess>{
    authorize_content_policy(app,id,headers,query,preview,actor,Some(context)).await
}
async fn authorize_content_policy(app:&App,id:&str,headers:&HeaderMap,query:&HashMap<String,String>,preview:bool,mut actor:Option<auth::Actor>,share:Option<&crate::pan_paid::SharePurchaseContext>)->Result<FileAccess>{
    let row=file(app,id).await?;
    let p=policy(app,&row.file_id).await?;
    let grant=grant(app,&row,&p,headers,query).await?;
    if actor.is_none() {
        if let Some(session)=grant.as_ref().and_then(|g|g.session_hash.as_deref()){
            actor=Some(auth::actor_from_session_hash(app,session).await?);
        }
    }
    let privileged=if let Some(a)=actor.as_ref(){
        if row.user_id==Some(a.id()) || a.require("pan:manage:file:download").is_ok(){
            pan_accounts::require_bound_email(app,a).await?;
            pan_files::access_file(app,a,&row.file_id,if preview{FilePurpose::Preview}else{FilePurpose::Download}).await?;
            true
        }else{false}
    }else{false};
    visible(&row,privileged)?;
    if let Some(g)=&grant {
        if g.purpose!="unlock" && !(preview && g.purpose=="office") && g.purpose!=if preview{"preview"}else{"download"}{return Err(AppError::forbidden());}
    }
    if !privileged {
        if let Some(hash)=&p.password_hash {
            if grant.as_ref().is_none_or(|g|!matches!(g.purpose.as_str(),"unlock"|"office")) {
                let code=query.get("legacy_code").ok_or_else(||AppError(StatusCode::UNAUTHORIZED,"请输入文件提取码".into()))?;
                if !auth::verify_access_code(app,code.clone(),hash.clone()).await? {return Err(AppError(StatusCode::UNAUTHORIZED,"提取码错误".into()));}
            }
        }
        if p.price_cents>0 && !share.is_some_and(|s|s.covers(&row.file_id)) {
            let mut purchased=crate::pan_paid::file_access(app,&row,headers,actor.as_ref()).await?;
            if !purchased && preview {
                if let Some(hash)=grant.as_ref().filter(|g|g.purpose=="office").and_then(|g|g.paid_guest_hash.as_deref()) {
                    purchased=crate::pan_paid::file_access_for_guest_hash(app,&row,hash).await?;
                }
            }
            if !purchased{return Err(AppError(StatusCode::PAYMENT_REQUIRED,"请先购买文件下载授权".into()));}
        }
        if preview {
            let allowed=if let Some(owner)=row.user_id {
                let effective=crate::pan_billing::effective(app,owner).await?;
                effective.enabled==1 && effective.allow_preview==1
            } else {
                let allowed:Option<i8>=sqlx::query_scalar("SELECT g.allow_preview FROM pan_user_storage s JOIN pan_file_groups g ON g.group_id=s.group_id WHERE s.principal=? AND g.enabled=1")
                    .bind(&row.principal).fetch_optional(&app.pool).await?;
                allowed==Some(1)
            };
            if !allowed{return Err(AppError::forbidden());}
        }
    }
    Ok(row)
}
fn public_record(row:&FileAccess,p:&Policy,privileged:bool,site_base:&str,download_base:&str)->Value{
    let content_allowed=matches!(row.security_status.as_str(),"normal"|"approved");
    let direct=content_allowed&&p.password_hash.is_none()&&p.price_cents==0&&matches!(row.visibility.as_str(),"public"|"hidden");
    let download=if !content_allowed{Value::Null}else if direct{json!(crate::pan_transfer::content_url(download_base,"d",&row.file_id,&row.extension))}else{json!(format!("{site_base}/d/{}",row.file_id))};
    let preview=if !content_allowed{Value::Null}else if direct{json!(crate::pan_transfer::content_url(download_base,"v",&row.file_id,&row.extension))}else{json!(format!("{site_base}/v/{}",row.file_id))};
    json!({"fileId":row.file_id,"name":mask_public_text(&row.name),"extension":mask_public_text(&row.extension),"size":row.byte_size,"createdAt":row.created_at,"passwordRequired":p.password_hash.is_some(),"priceCents":p.price_cents,"visibility":row.visibility,"securityStatus":row.security_status,"contentAllowed":content_allowed,"referenceAllowed":content_allowed,"accessScope":if privileged{"privileged"}else{"public"},"uploadIp":if privileged{row.upload_ip.clone().map(Value::String).unwrap_or(Value::Null)}else{row.upload_ip.as_deref().map(mask_ip).map(Value::String).unwrap_or(Value::Null)},"uploadIpLocation":row.upload_ip_location,"url":format!("{site_base}/f/{}",row.file_id),"downloadUrl":download,"previewUrl":preview})
}
fn mask_ip(raw:&str)->String{match raw.parse::<std::net::IpAddr>(){Ok(std::net::IpAddr::V4(v))=>{let o=v.octets();format!("{}.{}.{}.*",o[0],o[1],o[2])},Ok(std::net::IpAddr::V6(v))=>format!("{}:*",v.segments()[0]),Err(_)=>String::new()}}
async fn traffic(app:&App,id:&str)->Result<Value>{
    let row:(i64,i64,i64,i64,i64,i64,Option<String>)=sqlx::query_as("SELECT CAST(COALESCE(MAX(b.legacy_accesses),0) AS SIGNED),CAST(COALESCE(MAX(b.legacy_downloads),0) AS SIGNED),CAST(COALESCE(MAX(b.legacy_previews),0) AS SIGNED),CAST(COALESCE(SUM(d.full_downloads),0) AS SIGNED),CAST(COALESCE(SUM(d.range_requests),0) AS SIGNED),CAST(COALESCE(SUM(d.previews),0) AS SIGNED),MAX(b.source) FROM pan_files f LEFT JOIN pan_file_metric_baseline b ON b.file_id=f.file_id LEFT JOIN pan_access_daily d ON d.file_id=f.file_id WHERE f.file_id=? GROUP BY f.file_id")
        .bind(id).fetch_one(&app.pool).await?;
    Ok(json!({"historicalAccesses":row.0,"historicalDownloads":row.1,"historicalPreviews":row.2,"completedDownloads":row.3,"rangeRequests":row.4,"previews":row.5,"totalDownloads":row.1.saturating_add(row.3),"historicalSource":row.6,"historicalDefinition":"迁移前旧站文件级累计值；来源缺失时为0，不用新统计推测","currentDefinition":"RustPan成功传完的完整GET下载；Range、HEAD、预览和失败请求不计入"}))
}
async fn metadata(State(app):State<App>,Path(id):Path<String>,mut headers:HeaderMap)->Result<Json<Value>>{
    match file(&app,&id).await {
        Ok(row)=>{
            let a=optional_actor(&app,&mut headers).await?;
            let privileged=a.as_ref().is_some_and(|a|row.user_id==Some(a.id()) || a.require("pan:manage:file:list").is_ok());
            if privileged {
                if let Some(a)=a.as_ref(){pan_files::access_file(&app,a,&row.file_id,FilePurpose::Metadata).await?;}
                if row.deleted_at.is_some(){return Err(AppError(StatusCode::GONE,"文件已删除".into()));}
            }else{
                // Public/hidden metadata remains visible while content stays gated.
                metadata_visible(&row)?;
            }
            let policy=policy(&app,&row.file_id).await?;
            let base=crate::pan_transfer::download_base(&app).await?;
            let mut record=public_record(&row,&policy,privileged,&app.url,&base);
            let summaries=crate::pan_moderation::security_summaries(&app,&[row.file_id.clone()],if privileged{crate::pan_moderation::SummaryAudience::Owner}else{crate::pan_moderation::SummaryAudience::Public}).await?;
            record["securitySummary"]=summaries.get(&row.file_id).cloned().unwrap_or(Value::Null);
            if record["securitySummary"]["storageUnavailable"]==true {
                record["contentAllowed"]=json!(false);record["referenceAllowed"]=json!(false);
                record["downloadUrl"]=Value::Null;record["previewUrl"]=Value::Null;
            }
            record["storageProfile"]=pan_storage::lifecycle_profiles(&app,&[row.object_id]).await?.get(&row.object_id).cloned().unwrap_or(Value::Null);
            record["previewProfile"]=crate::pan_preview::stored(&app,&row).await?;
            record["traffic"]=traffic(&app,&row.file_id).await?;
            Ok(Json(data(record)))
        },
        Err(e) if e.0==StatusCode::NOT_FOUND=>{
            if let Some(mut v) = pan_storage::tombstone(&app, &id).await? {
                if let Some(name) = v["name"].as_str() {
                    v["name"] = json!(mask_public_text(name));
                }
                Ok(Json(data(json!({"cleaned":true,"file":v,"message":"文件已按免费存储池清理规则回收"}))))
            } else { Err(e) }
        },
        Err(e)=>Err(e)
    }
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct HomeQuery { keyword:Option<String>, kind:Option<String>, status:Option<String>, sort:Option<String>, page_num:Option<u32>, page_size:Option<u32> }
fn public_kind(extension:&str)->&'static str {
    match extension.to_ascii_lowercase().as_str() {
        "jpg"|"jpeg"|"png"|"gif"|"webp"|"bmp"|"svg" => "image",
        "mp4"|"webm"|"mov"|"m4v"|"ogg"|"ogv" => "video",
        "mp3"|"wav"|"m4a"|"flac"|"aac"|"oga"|"opus" => "audio",
        "txt"|"md"|"pdf"|"doc"|"docx"|"xls"|"xlsx"|"ppt"|"pptx" => "document",
        "zip"|"rar"|"7z"|"tar"|"gz"|"bz2"|"xz" => "archive",
        _ => "other",
    }
}
fn push_home_filter<'a>(query:&mut QueryBuilder<'a,MySql>,keyword:&'a str,kind:&str,status:&str){
    if !keyword.is_empty(){
        let pattern=format!("%{keyword}%");
        query.push(" AND (f.name LIKE ").push_bind(pattern.clone())
            .push(" OR CAST(f.file_id AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern.clone())
            .push(" OR CAST(o.md5 AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern.clone())
            .push(" OR CAST(COALESCE(o.sha256,'') AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern.clone())
            .push(" OR EXISTS(SELECT 1 FROM pan_file_alias x WHERE x.file_id=f.file_id AND CAST(x.alias AS CHAR CHARACTER SET utf8mb4) LIKE ").push_bind(pattern).push("))");
    }
    let extensions:&[&str]=match kind {
        "image"=>&["jpg","jpeg","png","gif","webp","bmp","svg"],
        "video"=>&["mp4","webm","mov","m4v","ogg","ogv"],
        "audio"=>&["mp3","wav","m4a","flac","aac","oga","opus"],
        "document"=>&["txt","md","pdf","doc","docx","xls","xlsx","ppt","pptx"],
        "archive"=>&["zip","rar","7z","tar","gz","bz2","xz"],
        _=>&[],
    };
    if !extensions.is_empty(){query.push(" AND LOWER(f.extension) IN (");let mut values=query.separated(",");for extension in extensions{values.push_bind(*extension);}values.push_unseparated(")");}
    else if kind=="other" {query.push(" AND LOWER(f.extension) NOT IN ('jpg','jpeg','png','gif','webp','bmp','svg','mp4','webm','mov','m4v','ogg','ogv','mp3','wav','m4a','flac','aac','oga','opus','txt','md','pdf','doc','docx','xls','xlsx','ppt','pptx','zip','rar','7z','tar','gz','bz2','xz')");}
    if let Some(filter)=crate::pan_moderation::queue_filter(status){query.push(filter);}
    else if matches!(status,"manual_review"|"blocked"){query.push(" AND f.security_status=").push_bind(status.to_owned());}
}
async fn upload_policy(State(app):State<App>)->Result<Json<Value>>{
    let group=db::one(&app.pool,"SELECT enabled,allow_upload,max_file_bytes FROM pan_file_groups WHERE group_id=2",&[]).await?;
    let global=crate::env("RUSTPAN_MAX_FILE_BYTES","1073741824").parse::<i64>().ok().filter(|n|*n>=1 && *n<=8*1024*1024*1024).unwrap_or(1024*1024*1024);
    let enabled=crate::env("RUSTPAN_ANONYMOUS_UPLOAD","false")=="true" && db::num(&group["enabled"])==1 && db::num(&group["allowUpload"])==1;
    let group_limit=db::num(&group["maxFileBytes"]);let limit=if group_limit>0{global.min(group_limit)}else{global};
    Ok(Json(data(json!({"anonymousEnabled":enabled,"maxFileBytes":limit,"chunkBytes":8*1024*1024,"expiresInHours":24,"requiresReview":true}))))
}
async fn home(State(app):State<App>,Query(q):Query<HomeQuery>)->Result<Json<Value>>{
    let keyword=q.keyword.unwrap_or_default().chars().take(180).collect::<String>();
    let kind=q.kind.unwrap_or_else(||"all".into()).to_ascii_lowercase();
    if !["all","image","video","audio","document","archive","other"].contains(&kind.as_str()){return Err(AppError::bad("文件类型筛选无效"));}
    let status=q.status.unwrap_or_else(||"all".into()).to_ascii_lowercase();
    if !["all","passed","detecting","queued","manual_review","blocked"].contains(&status.as_str()){return Err(AppError::bad("检测状态筛选无效"));}
    let sort=q.sort.unwrap_or_else(||"latest".into());
    if !["latest","oldest","size_desc","size_asc","recent_downloads"].contains(&sort.as_str()){return Err(AppError::bad("排序方式无效"));}
    let size=q.page_size.unwrap_or(5).clamp(1,200);let page=q.page_num.unwrap_or(1).clamp(1,100_000);
    // Visibility controls listing; moderation controls content, not metadata.
    let filter="f.deleted_at IS NULL AND f.visibility='public'";
    let mut count=QueryBuilder::<MySql>::new(format!("SELECT COUNT(*) FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE {filter}"));
    push_home_filter(&mut count,&keyword,&kind,&status);
    let total:i64=count.build_query_scalar().fetch_one(&app.pool).await?;
    let recent_join=if sort=="recent_downloads"{" LEFT JOIN (SELECT file_id,SUM(full_downloads) downloads30 FROM pan_access_daily WHERE day>=DATE_SUB(UTC_DATE(),INTERVAL 29 DAY) GROUP BY file_id) recent ON recent.file_id=f.file_id"}else{""};
    let mut query=QueryBuilder::<MySql>::new(format!("SELECT f.file_id,f.object_id,f.name,f.extension,f.byte_size,f.created_at,f.security_status,CAST(IF(a.password_hash IS NULL,0,1) AS SIGNED) AS password_required,CAST(COALESCE(a.price_cents,0) AS SIGNED) AS price_cents,f.upload_ip,f.upload_ip_location FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id LEFT JOIN pan_file_access a ON a.file_id=f.file_id{recent_join} WHERE {filter}"));
    push_home_filter(&mut query,&keyword,&kind,&status);
    query.push(match sort.as_str(){"oldest"=>" ORDER BY f.created_at ASC,f.file_id ASC","size_desc"=>" ORDER BY f.byte_size DESC,f.file_id DESC","size_asc"=>" ORDER BY f.byte_size ASC,f.file_id ASC","recent_downloads"=>" ORDER BY COALESCE(recent.downloads30,0) DESC,f.created_at DESC,f.file_id DESC",_=>" ORDER BY f.created_at DESC,f.file_id DESC"});
    query.push(" LIMIT ").push_bind(i64::from(size)).push(" OFFSET ").push_bind(i64::from(page-1)*i64::from(size));
    let source=query.build_query_as::<PublicSummary>().fetch_all(&app.pool).await?;
    let (profiles,free_pool)=pan_storage::lifecycle_profiles_with_pool(&app,&source.iter().map(|r|r.object_id).collect::<Vec<_>>()).await?;
    let summaries=crate::pan_moderation::security_summaries(&app,&source.iter().map(|r|r.file_id.clone()).collect::<Vec<_>>(),crate::pan_moderation::SummaryAudience::Public).await?;
    let mut rows=Vec::new();
    for row in source {
        let content_allowed=matches!(row.security_status.as_str(),"normal"|"approved")&&summaries.get(&row.file_id).is_none_or(|summary|summary["storageUnavailable"]!=true);
        rows.push(json!({"fileId":row.file_id,"name":mask_public_text(&row.name),"extension":mask_public_text(&row.extension),"kind":public_kind(&row.extension),"securitySummary":summaries.get(&row.file_id),"size":row.byte_size,"createdAt":row.created_at,"securityStatus":row.security_status,"contentAllowed":content_allowed,"referenceAllowed":content_allowed,"passwordRequired":row.password_required==1,"priceCents":row.price_cents,"uploadIp":row.upload_ip.as_deref().map(mask_ip),"uploadIpLocation":row.upload_ip_location,"storageProfile":profiles.get(&row.object_id).cloned().unwrap_or(Value::Null),"url":format!("/f/{}",row.file_id)}));
    }
    Ok(Json(data(json!({"rows":rows,"total":total,"pageNum":page,"pageSize":size,"freePool":free_pool}))))
}
#[derive(Deserialize)]
struct UnlockInput { code:String }
async fn unlock(State(app):State<App>,Path(id):Path<String>,ConnectInfo(peer):ConnectInfo<SocketAddr>,headers:HeaderMap,Json(input):Json<UnlockInput>)->Result<Response>{
    app.gates.lock().unwrap().rate(format!("pan:unlock:{}",crate::request_context::client_ip(peer,&headers)),40)?;
    let row=file(&app,&id).await?;visible(&row,false)?;
    let p=policy(&app,&row.file_id).await?;
    let hash=p.password_hash.as_deref().ok_or_else(||AppError::bad("此文件没有提取码"))?;
    if input.code.chars().count()>256 || input.code.chars().any(char::is_control) || !auth::verify_access_code(&app,input.code,hash.to_owned()).await? {return Err(AppError(StatusCode::UNAUTHORIZED,"提取码错误".into()));}
    if let Some(origin)=headers.get(header::ORIGIN).and_then(|h|h.to_str().ok()) {
        if origin!=app.url{return Err(AppError::forbidden());}
    }
    let token=issue(&app,&row,&p,"unlock",None,3600).await?;
    let mut res=Json(data(json!({"unlocked":true,"expiresIn":3600}))).into_response();
    let cookie=format!("pan_file_{}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=3600{}",row.file_id,token,if app.url.starts_with("https://"){"; Secure"}else{""});
    res.headers_mut().insert(header::SET_COOKIE,HeaderValue::from_str(&cookie).map_err(|_|AppError::bad("授权失败"))?);
    Ok(res)
}
async fn issue(app:&App,row:&FileAccess,p:&Policy,purpose:&str,session:Option<String>,seconds:i64)->Result<String>{
    let token=auth::random_hex(32);
    sqlx::query("INSERT INTO pan_file_grant(token_hash,file_id,access_version,purpose,session_hash,expires_at) VALUES (?,?,?,?,?,DATE_ADD(NOW(),INTERVAL ? SECOND))")
        .bind(auth::token_hash(&token)).bind(&row.file_id).bind(p.access_version).bind(purpose).bind(session).bind(seconds).execute(&app.pool).await?;
    Ok(token)
}
async fn link_info(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap)->Result<Json<Value>>{
    let a=auth::actor(&app,&headers).await?;pan_accounts::require_bound_email(&app,&a).await?;
    let row=pan_files::access_file(&app,&a,&id,FilePurpose::Metadata).await?;
    let p=policy(&app,&id).await?;
    Ok(Json(data(json!({"fileId":id,"visibility":row.visibility,"visibilityLocked":row.storage_pool=="free_local","passwordRequired":p.password_hash.is_some(),"url":format!("{}/f/{}",app.url,id),"priceCents":p.price_cents}))))
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct LinkInput { visibility:String, extraction_code:Option<String>, #[serde(default)] clear_code:bool }
async fn update_link(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap,Json(input):Json<LinkInput>)->Result<Json<Value>>{
    let a=auth::actor(&app,&headers).await?;pan_accounts::require_bound_email(&app,&a).await?;
    let row=pan_files::access_file(&app,&a,&id,FilePurpose::Metadata).await?;
    a.require(if row.user_id==Some(a.id()){"pan:file:edit"}else{"pan:manage:file:edit"})?;
    if row.deleted_at.is_some(){return Err(AppError::missing());}
    if !matches!(input.visibility.as_str(),"public"|"hidden"|"private"|"paused"){return Err(AppError::bad("文件可见性无效"));}
    if row.storage_pool=="free_local"&&input.visibility!="public"{return Err(AppError::bad("公益免费存储的文件必须公开展示"));}
    let update_code=input.clear_code || input.extraction_code.is_some();
    let hash=if input.clear_code {None} else if let Some(code)=input.extraction_code {
        if !(4..=32).contains(&code.chars().count()) || code.chars().any(char::is_control){return Err(AppError::bad("提取码需4至32个字符"));}
        Some(auth::hash_access_code(&app,code,12).await?)
    }else{None};
    let mut tx=app.pool.begin().await?;
    sqlx::query("INSERT IGNORE INTO pan_file_access(file_id) VALUES (?)").bind(&id).execute(&mut *tx).await?;
    sqlx::query("UPDATE pan_file_access SET access_version=access_version+1 WHERE file_id=?").bind(&id).execute(&mut *tx).await?;
    if update_code {sqlx::query("UPDATE pan_file_access SET password_hash=? WHERE file_id=?").bind(hash).bind(&id).execute(&mut *tx).await?;}
    sqlx::query("UPDATE pan_files SET visibility=?,updated_at=NOW() WHERE file_id=? AND deleted_at IS NULL").bind(input.visibility).bind(&id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM pan_file_grant WHERE file_id=?").bind(&id).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO pan_file_events(actor_user_id,principal,file_id,action,detail) VALUES (?,?,?,'file.link','visibility or extraction policy changed')")
        .bind(a.id()).bind(&row.principal).bind(&id).execute(&mut *tx).await?;
    tx.commit().await?;Ok(Json(data(json!({"fileId":id,"url":format!("{}/f/{}",app.url,id)}))))
}
#[derive(Deserialize)]
struct StreamInput { purpose:String }
async fn stream_token(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap,Json(input):Json<StreamInput>)->Result<Json<Value>>{
    if !matches!(input.purpose.as_str(),"preview"|"download"){return Err(AppError::bad("用途无效"));}
    let a=auth::actor(&app,&headers).await?;pan_accounts::require_bound_email(&app,&a).await?;
    app.gates.lock().unwrap().rate(format!("pan:stream:{}",a.id()),120)?;
    let row=pan_files::access_file(&app,&a,&id,if input.purpose=="preview"{FilePurpose::Preview}else{FilePurpose::Download}).await?;
    let p=policy(&app,&id).await?;
    let token=issue(&app,&row,&p,&input.purpose,Some(auth::token_hash(&auth::bearer(&headers))),300).await?;
    let base=crate::pan_transfer::download_base(&app).await?;
    Ok(Json(data(json!({"url":format!("{}/{}/{}?access={}",base,if input.purpose=="preview"{"v"}else{"d"},id,token),"expiresIn":300}))))
}
async fn content(State(app):State<App>,Path(id):Path<String>,Query(query):Query<HashMap<String,String>>,ConnectInfo(peer):ConnectInfo<SocketAddr>,mut headers:HeaderMap,uri:axum::http::Uri,method:Method)->Result<Response>{
    if upload_only_host(&headers){return Ok(canonical_redirect(&app,&uri));}
    if embedded_navigation(&headers){return Ok(browser_prompt());}
    let (id,password)=legacy_parts(&id)?;
    let mut query=query;
    if let Some(code)=password.or_else(||query.get("password").cloned()).or_else(||query.get("pwd").cloned()){query.insert("legacy_code".into(),code);}
    if query.contains_key("legacy_code"){app.gates.lock().unwrap().rate(format!("pan:unlock:{}",crate::request_context::client_ip(peer,&headers)),40)?;}
    let preview=!uri.path().contains("/d/") && !uri.path().contains("/down.php");
    let actor = optional_actor(&app, &mut headers).await?;
    let row=match authorize_content_for_actor(&app,&id,&headers,&query,preview,actor).await{
        Ok(row)=>row,
        Err(e) if e.0==StatusCode::NOT_FOUND=>{if pan_storage::tombstone(&app,&id).await?.is_some(){return Err(AppError(StatusCode::GONE,"文件已按存储池规则回收".into()));}return Err(e);},
        Err(e)=>return Err(e)
    };
    let requested_extension=uri.path().rsplit('/').next()
        .map(|name|name.split('&').next().unwrap_or(name))
        .and_then(|name|name.split_once('.').map(|(_,ext)|ext.to_ascii_lowercase()));
    if requested_extension.as_deref().is_some_and(|ext|ext!=row.extension.to_ascii_lowercase()){return Err(AppError::missing());}
    // Keep public delivery behind RustPan so every request rechecks the current
    // moderation state. A long-lived object URL cannot be revoked immediately
    // when a previously approved file is queued again or blocked.
    if uri.path().contains("/o/") || (uri.path().contains("/view.php") && ["doc","docx","xls","xlsx","ppt","pptx"].contains(&row.extension.as_str())) {
        if !["doc","docx","xls","xlsx","ppt","pptx"].contains(&row.extension.as_str()){return Err(AppError::bad("该文件不是受支持的Office文档"));}
        if row.byte_size>25*1024*1024{return Err(AppError::bad("在线Office预览最多25MiB，请下载后打开"));}
        app.gates.lock().unwrap().rate(format!("pan:office:{}",crate::request_context::client_ip(peer,&headers)),60)?;
        let p=policy(&app,&row.file_id).await?;
        let incoming=grant(&app,&row,&p,&headers,&query).await?;
        let session=if !auth::bearer(&headers).is_empty(){Some(auth::token_hash(&auth::bearer(&headers)))}else{incoming.as_ref().and_then(|g|g.session_hash.clone())};
        let paid_subjects=[crate::pan_paid::browser_subject_hash(&headers),crate::pan_paid::guest_hash(&headers),incoming.and_then(|g|g.paid_guest_hash)];
        let token=issue(&app,&row,&p,"office",session,300).await?;
        for hash in paid_subjects.into_iter().flatten() {
            // This digest is accepted only after the whole gate above. The Office fetch
            // rechecks the underlying purchase and browser session on every request.
            if crate::pan_paid::file_access_for_guest_hash(&app,&row,&hash).await? {
                sqlx::query("UPDATE pan_file_grant SET paid_guest_hash=? WHERE token_hash=? AND purpose='office'")
                    .bind(hash).bind(auth::token_hash(&token)).execute(&app.pool).await?;
                break;
            }
        }
        // The viewer selects Word, Excel, or PowerPoint from the source path suffix.
        let source=format!("{}/v/{}.{}?access={}",app.url.trim_end_matches('/'),row.file_id,row.extension,token);
        let target=format!("https://view.officeapps.live.com/op/view.aspx?src={}",percent_encoding::utf8_percent_encode(&source,percent_encoding::NON_ALPHANUMERIC));
        let mut r=Redirect::temporary(&target).into_response();
        r.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));
        r.headers_mut().insert(header::REFERRER_POLICY,HeaderValue::from_static("no-referrer"));
        return Ok(r);
    }
    let mut response=pan_storage::serve_content(&app,&row,&headers,method==Method::HEAD,preview).await?;
    response.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN,HeaderValue::from_static("*"));
    // Moderation, visibility, extraction-code, payment and deletion changes must
    // take effect on the next request. Shared caching would preserve bytes beyond
    // those state changes even though this handler re-authorizes every request.
    response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("private, no-store"));
    response.headers_mut().insert("cdn-cache-control",HeaderValue::from_static("private, no-store"));
    Ok(response)
}
async fn legacy_content(State(app):State<App>,ConnectInfo(peer):ConnectInfo<SocketAddr>,headers:HeaderMap,uri:axum::http::Uri,method:Method)->Result<Response>{
    let q:HashMap<String,String>=serde_urlencoded::from_str(uri.query().unwrap_or("")).map_err(|_|AppError::bad("参数无效"))?;
    let tail=uri.path().split(".php/").nth(1).unwrap_or("");
    let tail=percent_encoding::percent_decode_str(tail).decode_utf8().map_err(|_|AppError::bad("路径无效"))?;
    let raw=q.get("hash").cloned().unwrap_or_else(||tail.into_owned());
    let (id,password)=legacy_parts(&raw)?;
    if uri.path().contains("file.php") || uri.path().contains("player.php") {
        let fragment=password.or_else(||q.get("password").cloned()).or_else(||q.get("pwd").cloned()).map(|p|format!("#code={}",percent_encoding::utf8_percent_encode(&p,percent_encoding::NON_ALPHANUMERIC))).unwrap_or_default();
        let target=format!("/f/{id}{fragment}");let mut r=Redirect::temporary(&target).into_response();
        r.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));r.headers_mut().insert(header::REFERRER_POLICY,HeaderValue::from_static("no-referrer"));return Ok(r);
    }
    content(State(app),Path(raw),Query(q),ConnectInfo(peer),headers,uri,method).await
}
pub(crate) async fn options()->Response{
    (StatusCode::NO_CONTENT,[(header::ACCESS_CONTROL_ALLOW_ORIGIN,"*"),(header::ACCESS_CONTROL_ALLOW_METHODS,"GET, HEAD, OPTIONS"),(header::ACCESS_CONTROL_ALLOW_HEADERS,"Range, If-Range"),(header::ACCESS_CONTROL_EXPOSE_HEADERS,"Content-Length, Content-Range, Accept-Ranges, ETag")]).into_response()
}
fn embedded_navigation(headers:&HeaderMap)->bool{
    let ua=headers.get(header::USER_AGENT).and_then(|h|h.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let navigation=headers.get("sec-fetch-dest").and_then(|h|h.to_str().ok())==Some("document") || (headers.get("sec-fetch-dest").is_none() && headers.get(header::ACCEPT).and_then(|h|h.to_str().ok()).is_some_and(|a|a.contains("text/html")));
    navigation && (ua.contains("micromessenger") || ua.contains("qq/") || ua.contains("mqqbrowser"))
}
fn upload_only_host(headers:&HeaderMap)->bool{
    ["x-forwarded-host",header::HOST.as_str()].into_iter().filter_map(|name|headers.get(name))
        .filter_map(|value|value.to_str().ok()).flat_map(|value|value.split(','))
        .filter_map(|value|value.trim().split(':').next())
        .any(|host|!host.is_empty() && host.eq_ignore_ascii_case(&crate::env("RUSTPAN_UPLOAD_HOST","")))
}
fn canonical_redirect(app:&App,uri:&axum::http::Uri)->Response{
    let suffix=uri.path_and_query().map(|value|value.as_str()).unwrap_or("/");
    let mut response=Redirect::temporary(&format!("{}{suffix}",app.url.trim_end_matches('/'))).into_response();
    response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));
    response
}
fn browser_prompt()->Response{
    let mut r=Html("<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>请使用系统浏览器打开</title><body style=\"font:16px system-ui;margin:10vh auto;padding:24px;max-width:560px\"><h1>请使用系统浏览器打开</h1><p>点击右上角菜单，选择在浏览器中打开，继续访问文件。</p></body></html>").into_response();
    r.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));
    r.headers_mut().insert("x-robots-tag",HeaderValue::from_static("noindex, nofollow"));r
}
pub fn escape(s:&str)->String{s.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&#39;")}
async fn shell(app:&App,title:&str,description:&str,noindex:bool)->Result<Response>{
    shell_language(app,title,description,noindex,"zh-CN").await
}
async fn shell_language(app:&App,title:&str,description:&str,noindex:bool,language:&str)->Result<Response>{
    let template=tokio::fs::read_to_string("public/admin/portal/index.html").await.map_err(|_|AppError(StatusCode::SERVICE_UNAVAILABLE,"门户前端尚未发布".into()))?;
    let title=escape(title);let description=escape(description);
    let (loading,reload,home,noscript)=match language{"zh-CN"=>("页面资源正在加载；若长时间没有变化，请重新加载当前页面。","重新加载页面","返回首页","请启用JavaScript以使用上传、下载和文件管理。"),"ja-JP"=>("ページを読み込んでいます。時間がかかる場合は再読み込みしてください。","再読み込み","ホーム","アップロード、ダウンロード、ファイル管理には JavaScript を有効にしてください。"),_=>("Page resources are loading. Reload if this takes too long.","Reload","Home","Enable JavaScript to upload, download and manage files.")};
    let fallback=format!("<div id=\"app\"><main style=\"max-width:680px;margin:12vh auto;padding:24px;font:16px/1.7 system-ui;color:#172033\"><h1>{title}</h1><p>{description}</p><p>{loading}</p><p><a href=\"\" style=\"margin-right:18px\">{reload}</a><a href=\"/\">{home}</a></p><noscript>{noscript}</noscript></main></div>");
    let mut alternates=PUBLIC_LANGUAGES.iter().map(|(key,html)|if *key=="zh"{format!("<link rel=\"alternate\" hreflang=\"{html}\" href=\"{}/\">",app.url)}else{format!("<link rel=\"alternate\" hreflang=\"{html}\" href=\"{}/{key}/\">",app.url)}).collect::<String>();
    alternates.push_str(&format!("<link rel=\"alternate\" hreflang=\"x-default\" href=\"{}/\">",app.url));
    let html=template.replace("__UPLOAD_HOST__",&escape(&crate::env("RUSTPAN_UPLOAD_HOST","").to_ascii_lowercase())).replace("__PAN_ORIGIN__",&escape(&app.url)).replace("<html lang=\"zh-CN\"",&format!("<html lang=\"{language}\"")).replace("__PAN_TITLE__",&title).replace("__PAN_DESCRIPTION__",&description).replace("__PAN_ROBOTS__",if noindex{"noindex, nofollow"}else{"index, follow"}).replace("</head>",&format!("{alternates}</head>")).replace("<div id=\"app\"></div>",&fallback);
    let mut r=Html(html).into_response();
    r.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));
    r.headers_mut().insert(header::REFERRER_POLICY,HeaderValue::from_static("no-referrer"));
    let origins=crate::pan_transfer::content_origins(app).await?;
    let csp=format!("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; media-src {origins}; connect-src {origins}; frame-src {origins}; base-uri 'none'; frame-ancestors 'none'; form-action 'self'");
    r.headers_mut().insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_str(&csp).map_err(|_|AppError::bad("门户内容策略无效"))?);
    if noindex{r.headers_mut().insert("x-robots-tag",HeaderValue::from_static("noindex, nofollow, noarchive"));}
    let _=app;Ok(r)
}
async fn localized_portal(State(app):State<App>,headers:HeaderMap,uri:axum::http::Uri)->Result<Response>{
    if embedded_navigation(&headers){return Ok(browser_prompt())}
    let key=uri.path().split('/').nth(1).unwrap_or_default();
    let language=public_language(key).ok_or_else(AppError::missing)?;
    let home=uri.path()==format!("/{key}")||uri.path()==format!("/{key}/");
    let source=vec!["白云Rust外链网盘公开文件".to_owned(),"浏览、预览和下载公开文件".to_owned()];
    let translated=crate::pan_moderation::translate_texts(&app,key,"portal_seo",&source).await.unwrap_or(source);
    shell_language(&app,&translated[0],&translated[1],!home,language).await
}
async fn portal(State(app):State<App>,headers:HeaderMap,uri:axum::http::Uri)->Result<Response>{
    if upload_only_host(&headers)&&uri.path()!="/upload"{return Ok(Redirect::temporary("/upload").into_response());}
    if embedded_navigation(&headers){return Ok(browser_prompt());}
    let site=extra::settings(&app,"site",true).await?;
    shell(&app,&db::scalar(&site["title"]),&db::scalar(&site["description"]),false).await
}
async fn payment_page(State(app):State<App>,headers:HeaderMap,uri:axum::http::Uri)->Result<Response>{
    if upload_only_host(&headers){return Ok(canonical_redirect(&app,&uri));}
    if embedded_navigation(&headers){return Ok(browser_prompt());}
    shell(&app,"购买结果 - 白云Rust外链网盘","核对订单收款与下载授权",true).await
}
pub(crate) async fn share_shell(app:&App,headers:&HeaderMap,uri:&axum::http::Uri)->Result<Response>{
    if upload_only_host(headers){return Ok(canonical_redirect(app,uri));}
    if embedded_navigation(headers){return Ok(browser_prompt());}
    shell(app,"文件分享 - 白云Rust外链网盘","查看分享内容并通过受控链接下载文件",true).await
}
async fn detail_page(State(app):State<App>,Path(id):Path<String>,headers:HeaderMap,uri:axum::http::Uri)->Result<Response>{
    if upload_only_host(&headers){return Ok(canonical_redirect(&app,&uri));}
    if embedded_navigation(&headers){return Ok(browser_prompt());}
    let (id,_password)=match legacy_parts(&id){Ok(v)=>v,Err(e)=>return detail_error(&app,e).await};
    match file(&app,&id).await{
        Ok(row)=>{
            if row.deleted_at.is_some(){return detail_error(&app,AppError(StatusCode::GONE,"文件已删除".into())).await}
            if metadata_visible(&row).is_ok(){return shell(&app,&mask_public_text(&row.name),"通过白云Rust外链网盘查看文件详情；预览与下载仍受安全审核控制",true).await}
            // Browser navigation normally has no Authorization header because
            // the SPA attaches its bearer token to the metadata request. Serve
            // a non-identifying shell so an owner can authenticate in-app; the
            // API still enforces owner/admin metadata permission and visibility.
            shell(&app,"文件详情","请登录后查看此非公开文件的详情",true).await
        },
        Err(e) if e.0==StatusCode::NOT_FOUND=>{if pan_storage::tombstone(&app,&id).await?.is_some(){shell(&app,"文件已清理","此文件已按免费存储池清理规则回收",true).await}else{detail_error(&app,e).await}},
        Err(e)=>detail_error(&app,e).await
    }
}
async fn detail_error(app:&App,error:AppError)->Result<Response>{
    let mut r=shell(app,"文件暂不可访问","请核对链接或联系文件所有者",true).await?;*r.status_mut()=error.0;Ok(r)
}
async fn robots()->Response{
    let allows=PUBLIC_LANGUAGES.iter().map(|(key,_)|if *key=="zh"{"Allow: /$\n".to_owned()}else{format!("Allow: /{key}/$\n")}).collect::<String>();
    ([ (header::CONTENT_TYPE,"text/plain; charset=utf-8"),(header::CACHE_CONTROL,"no-store") ],format!("User-agent: *\n{allows}Disallow: /admin\nDisallow: /api/\nDisallow: /f/\nDisallow: /d/\nDisallow: /v/\nDisallow: /o/\nDisallow: /player/\nDisallow: /pan/\nDisallow: /uploads/\nSitemap: /sitemap.xml\n")).into_response()
}
async fn sitemap(State(app):State<App>)->Response{let base=escape(app.url.trim_end_matches('/'));let urls=PUBLIC_LANGUAGES.iter().map(|(key,_)|if *key=="zh"{format!("<url><loc>{base}/</loc></url>")}else{format!("<url><loc>{base}/{key}/</loc></url>")}).collect::<String>();let body=format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{urls}</urlset>");([(header::CONTENT_TYPE,"application/xml; charset=utf-8"),(header::CACHE_CONTROL,"public, max-age=3600")],body).into_response()}
pub fn start(app:App){
    crate::drain::spawn(async move{let mut tick=tokio::time::interval(Duration::from_secs(300));while crate::drain::tick(&mut tick).await {let _=sqlx::query("DELETE FROM pan_file_grant WHERE expires_at<NOW() LIMIT 5000").execute(&app.pool).await;}});
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn browser_navigation_does_not_block_embedded_media(){
        let mut h=HeaderMap::new();h.insert(header::USER_AGENT,HeaderValue::from_static("MicroMessenger/8"));h.insert(header::ACCEPT,HeaderValue::from_static("text/html"));
        assert!(embedded_navigation(&h));h.insert("sec-fetch-dest",HeaderValue::from_static("image"));assert!(!embedded_navigation(&h));
    }
    #[test] fn html_metadata_cannot_escape_attributes(){assert_eq!(escape("\"><script>&'"),"&quot;&gt;&lt;script&gt;&amp;&#39;");}
    #[test] fn public_metadata_marks_privileged_scope_without_exposing_objects(){
        let row=FileAccess{file_id:"a".repeat(32),user_id:Some(7),principal:"user:7".into(),object_id:9,name:"demo.mp4".into(),extension:"mp4".into(),byte_size:12,visibility:"private".into(),security_status:"normal".into(),sha256:None,md5:"b".repeat(32),storage_pool:"free_local".into(),upload_ip:Some("203.0.113.8".into()),upload_ip_location:"测试地区".into(),object_path:"objects/private".into(),deleted_at:None,created_at:chrono::NaiveDateTime::default(),updated_at:chrono::NaiveDateTime::default()};
        let value=public_record(&row,&Policy{password_hash:None,access_version:1,price_cents:0},true,"https://site.example","https://cdn.example");
        assert_eq!(value["accessScope"],"privileged");assert_eq!(value["visibility"],"private");assert!(value.get("objectPath").is_none());
    }
    #[test] fn public_metadata_uses_real_extension_on_accelerated_content_urls(){
        let row=FileAccess{file_id:"a".repeat(32),user_id:Some(7),principal:"user:7".into(),object_id:9,name:"demo.JPG".into(),extension:"jpg".into(),byte_size:12,visibility:"public".into(),security_status:"normal".into(),sha256:None,md5:"b".repeat(32),storage_pool:"free_local".into(),upload_ip:None,upload_ip_location:String::new(),object_path:"objects/public".into(),deleted_at:None,created_at:chrono::NaiveDateTime::default(),updated_at:chrono::NaiveDateTime::default()};
        let value=public_record(&row,&Policy{password_hash:None,access_version:1,price_cents:0},false,"https://site.example","https://cdn.example");
        assert_eq!(value["downloadUrl"],"https://cdn.example/d/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.jpg");
        assert_eq!(value["previewUrl"],"https://cdn.example/v/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.jpg");
    }
    #[test] fn pending_public_detail_exposes_metadata_but_never_content(){
        let row=FileAccess{file_id:"c".repeat(32),user_id:Some(7),principal:"user:7".into(),object_id:9,name:"large-panorama.jpg".into(),extension:"jpg".into(),byte_size:30*1024*1024,visibility:"public".into(),security_status:"pending".into(),sha256:None,md5:"d".repeat(32),storage_pool:"free_local".into(),upload_ip:None,upload_ip_location:String::new(),object_path:"objects/pending".into(),deleted_at:None,created_at:chrono::NaiveDateTime::default(),updated_at:chrono::NaiveDateTime::default()};
        assert!(metadata_visible(&row).is_ok());assert!(visible(&row,false).is_err());
        let value=public_record(&row,&Policy{password_hash:None,access_version:1,price_cents:0},false,"https://site.example","https://cdn.example");
        assert_eq!(value["contentAllowed"],false);assert_eq!(value["referenceAllowed"],false);assert!(value["downloadUrl"].is_null());assert!(value["previewUrl"].is_null());
        let mut row=row;
        row.name="示例文件.apk".into();
        row.extension="apk".into();
        for status in ["pending","processing","manual_review","blocked"]{row.security_status=status.into();assert!(metadata_visible(&row).is_ok());assert!(visible(&row,false).is_err());let v=public_record(&row,&Policy{password_hash:None,access_version:1,price_cents:0},false,"https://site.example","https://cdn.example");assert!(v["downloadUrl"].is_null());assert!(v["previewUrl"].is_null());
            assert_eq!(v["name"], "示例文件.apk");
            assert_eq!(row.name, "示例文件.apk");
        }
        row.visibility="private".into();assert!(metadata_visible(&row).is_err());row.visibility="paused".into();assert!(metadata_visible(&row).is_err());row.visibility="public".into();row.deleted_at=Some(chrono::NaiveDateTime::default());assert!(metadata_visible(&row).is_err());
    }
}
