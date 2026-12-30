//! Legacy action framing around the Rust file service. No legacy state machine.
use super::*;
use axum::extract::{ConnectInfo, FromRequest, Multipart, Request};
use std::{collections::HashMap, net::SocketAddr};

static READERS: OnceLock<Arc<Semaphore>> = OnceLock::new();

pub fn router() -> Router<App> {
    let mut router=Router::new();
    for path in ["/ajax.php","/pan/ajax","/pan/ajax.php"] {
        router=router.route(path,post(handle));
    }
    let router=router.layer(DefaultBodyLimit::max(CHUNK_BYTES as usize+128*1024));
    let mut direct=Router::new();
    for path in ["/upload.php","/pan/upload.php","/pan/upload"]{direct=direct.route(path,post(direct_upload));}
    router.merge(direct.layer(DefaultBodyLimit::max(max_file_bytes() as usize+128*1024)))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,HeaderValue::from_static("no-store")))
}

async fn handle(State(app):State<App>,ConnectInfo(peer):ConnectInfo<SocketAddr>,request:Request)->Result<Json<Value>> {
    let mut headers=request.headers().clone();
    let query:HashMap<String,String>=serde_urlencoded::from_str(request.uri().query().unwrap_or("")).map_err(|_|AppError::bad("查询参数无效"))?;
    app.gates.lock().unwrap().rate(format!("pan:compat:{}",crate::request_context::client_ip(peer,&headers)),120)?;
    // Validate the session before receiving a possibly large multipart payload.
    if headers.contains_key(header::AUTHORIZATION) {bound_actor(&app,&headers).await?;}
    else if crate::env("RUSTPAN_ANONYMOUS_UPLOAD","false")!="true" {return Err(AppError(StatusCode::UNAUTHORIZED,"请登录后上传".into()));}
    let pool=READERS.get_or_init(||Arc::new(Semaphore::new(2))).clone();
    let permit=pool.try_acquire_owned().map_err(|_|AppError(StatusCode::TOO_MANY_REQUESTS,"上传繁忙，请稍后重试".into()))?;
    let multipart=headers.get(header::CONTENT_TYPE).and_then(|h|h.to_str().ok()).unwrap_or("").starts_with("multipart/form-data");
    let mut fields=query;
    let mut content=None;
    if multipart {
        let mut parts=Multipart::from_request(request,&app).await.map_err(|_|AppError::bad("上传表单格式无效"))?;
        let mut count=0;
        while let Some(mut field)=parts.next_field().await.map_err(|_|AppError::bad("上传表单不完整"))? {
            count+=1;if count>24{return Err(AppError::bad("表单字段过多"));}
            let name=field.name().unwrap_or("").to_owned();
            let file=matches!(name.as_str(),"file"|"myfile");
            let limit=if file {CHUNK_BYTES as usize}else{8192};
            let mut bytes=Vec::new();
            while let Some(chunk)=field.chunk().await.map_err(|_|AppError::bad("分片读取中断"))? {
                if bytes.len()+chunk.len()>limit{return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"兼容分片超过8MiB或表单字段过长".into()));}
                bytes.extend_from_slice(&chunk);
            }
            if file {
                if content.is_some(){return Err(AppError::bad("每次只接收一个分片"));}
                content=Some(bytes);
            } else {fields.insert(name,String::from_utf8(bytes).map_err(|_|AppError::bad("表单字符无效"))?);}
        }
    }else{
        let body=axum::body::to_bytes(request.into_body(),64*1024).await.map_err(|_|AppError::bad("表单超过64KiB"))?;
        let parsed:HashMap<String,String>=serde_urlencoded::from_bytes(&body).map_err(|_|AppError::bad("表单格式无效"))?;
        fields.extend(parsed);
    }
    drop(permit);
    let value=|key:&str|fields.get(key).cloned().unwrap_or_default();
    // Old clients can persist the explicit session/token fields; no hash-only anonymous writes.
    if !headers.contains_key("x-pan-upload-token") && !value("upload_token").is_empty(){
        headers.insert("x-pan-upload-token",HeaderValue::from_str(&value("upload_token")).map_err(|_|AppError::bad("上传凭证无效"))?);
    }
    let action=if value("action").is_empty(){value("act")}else{value("action")};
    let result=match action.as_str(){
        "share_create"|"share_save"|"share_delete"=>crate::pan_shares::legacy_action(&app,&headers,&action,&fields).await?,
        "pre_upload"=>{
            if !value("pwd").is_empty() || value("ispwd")=="1" {return Err(AppError::bad("请在文件上传完成后设置提取码"));}
            let input=UploadInput{name:value("name"),size:value("size").parse().map_err(|_|AppError::bad("文件大小无效"))?,sha256:None,md5:Some(value("hash")),max_overage_cents:value("max_overage_cents").parse().ok(),visibility:None,extraction_code:None};
            let instant_input=UploadInput{name:input.name.clone(),size:input.size,sha256:None,md5:input.md5.clone(),max_overage_cents:input.max_overage_cents,visibility:None,extraction_code:None};
            let upload_ip=Some(crate::request_context::client_ip(peer,&headers));
            if let Some(value)=try_instant_upload(&app,&headers,instant_input,upload_ip).await?{let mut result=done(value);result["exists"]=json!(1);return Ok(Json(result));}
            let (s,token)=new_session(&app,&headers,input,false,upload_ip).await?;
            json!({"code":0,"msg":"请继续上传分片","third":false,"exists":0,"hash":s.expected_md5,"chunksize":s.chunk_bytes,"chunks":s.part_count,"upload_id":s.upload_id,"upload_token":token})
        }
        "upload_part"|"complete_upload"=>{
            let id=owned_session(&app,&headers,&value("upload_id"),&value("hash")).await?;
            let s=get_session(&app,&headers,&id,false).await?;
            if s.status=="completed" || action=="complete_upload" {done(finish_upload(&app,&s).await?)}
            else {
                let index=value("chunk").parse::<i32>().unwrap_or(1)-1;
                let bytes=content.ok_or_else(||AppError::bad("请选择分片文件"))?;
                write_part(&app,&s,index,Body::from(bytes)).await?;
                let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_upload_parts WHERE upload_id=?").bind(&id).fetch_one(&app.pool).await?;
                if count==i64::from(s.part_count){done(finish_upload(&app,&s).await?)}
                else{json!({"code":0,"chunk":index+1,"upload_id":id})}
            }
        }
        "deleteFile"|"deleteFiles"|"restoreFiles"|"purgeFiles"|"emptyTrash"=>{
            let actor=bound_actor(&app,&headers).await?;
            let mut ids=Vec::new();
            let identifiers=value("hashes");let identifiers=if identifiers.is_empty(){value("hash")}else{identifiers};
            for input in identifiers.split([',','|']).filter(|s|!s.is_empty()).take(201){
                valid_id(input)?;
                let found:Vec<String>=sqlx::query_scalar("SELECT f.file_id FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.user_id=? AND (f.file_id=? OR o.md5=?) ORDER BY f.created_at DESC LIMIT 200")
                    .bind(actor.id()).bind(input).bind(input).fetch_all(&app.pool).await?;
                ids.extend(found);
            }
            ids.sort();ids.dedup();
            let operation=match action.as_str(){"restoreFiles"=>"restore","purgeFiles"=>"purge","emptyTrash"=>"emptyTrash",_=>"trash"};
            let Json(result)=batch_files(State(app.clone()),headers,Json(BatchInput{action:operation.into(),file_ids:ids})).await?;
            json!({"code":0,"msg":"操作已处理","data":result["data"]})
        }
        _=>return Err(AppError(StatusCode::NOT_IMPLEMENTED,"该兼容动作尚未接入，请使用统一后台对应功能".into())),
    };
    Ok(Json(result))
}

// Direct legacy forms still use the durable Rust sessions and 8 MiB part service.
// The only in-memory file buffer is one part; unknown-size forms reserve a bounded ceiling
// and shrink their reservation before the final partial part is written.
struct DirectSession {app:App,session:Option<Session>}
impl Drop for DirectSession{fn drop(&mut self){if let Some(session)=self.session.take(){let app=self.app.clone();tokio::spawn(async move{let _=close_session(&app,&session,"canceled").await;});}}}
async fn direct_upload(State(app):State<App>,ConnectInfo(peer):ConnectInfo<SocketAddr>,request:Request)->Result<Json<Value>>{
    let headers=request.headers().clone();
    app.gates.lock().unwrap().rate(format!("pan:compat-direct:{}",crate::request_context::client_ip(peer,&headers)),30)?;
    let limit=direct_limit(&app,&headers).await?;
    let total_header=headers.get(header::CONTENT_LENGTH).and_then(|v|v.to_str().ok()).and_then(|v|v.parse::<i64>().ok());
    if total_header.is_some_and(|size|size>max_file_bytes()+128*1024){return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"上传表单超过服务器上限".into()));}
    let mut fields:HashMap<String,String>=serde_urlencoded::from_str(request.uri().query().unwrap_or("")).map_err(|_|AppError::bad("查询参数无效"))?;
    let semaphore=READERS.get_or_init(||Arc::new(Semaphore::new(2))).clone();
    let _permit=semaphore.try_acquire_owned().map_err(|_|AppError(StatusCode::TOO_MANY_REQUESTS,"上传繁忙，请稍后重试".into()))?;
    let mut parts=Multipart::from_request(request,&app).await.map_err(|_|AppError::bad("请使用multipart文件上传表单"))?;
    let mut guard=DirectSession{app:app.clone(),session:None};let mut anonymous_token=None;
    let result=tokio::time::timeout(WRITE_TIMEOUT,async{
        let mut field_count=0;let mut actual=0_i64;
        while let Some(mut field)=tokio::time::timeout(Duration::from_secs(60),parts.next_field()).await.map_err(|_|AppError(StatusCode::REQUEST_TIMEOUT,"上传表单读取超时".into()))?.map_err(|_|AppError::bad("上传表单不完整"))?{
            field_count+=1;if field_count>24{return Err(AppError::bad("上传字段过多"));}
            let key=field.name().unwrap_or("").to_owned();
            let filename=field.file_name().map(str::to_owned);
            if matches!(key.as_str(),"file"|"myfile")&&filename.is_some(){
                if guard.session.is_some(){return Err(AppError::bad("每次直接上传只接收一个文件"));}
                let declared=fields.get("size").map(|v|v.parse::<i64>().map_err(|_|AppError::bad("文件大小无效"))).transpose()?;
                let ceiling=declared.unwrap_or_else(||total_header.unwrap_or(limit).min(limit));
                if ceiling<1||ceiling>limit{return Err(AppError::bad("文件超过当前可上传大小或可用配额"));}
                let name=fields.get("name").filter(|v|!v.is_empty()).cloned().unwrap_or_else(||filename.unwrap());
                let (session,token)=new_session(&app,&headers,UploadInput{name,size:ceiling,sha256:None,md5:None,max_overage_cents:None,visibility:None,extraction_code:None},false,Some(crate::request_context::client_ip(peer,&headers))).await?;
                anonymous_token=token;guard.session=Some(session);
                let mut buffer=Vec::with_capacity(CHUNK_BYTES as usize);let mut index=0_i32;
                while let Some(chunk)=tokio::time::timeout(Duration::from_secs(60),field.chunk()).await.map_err(|_|AppError(StatusCode::REQUEST_TIMEOUT,"文件流读取超时".into()))?.map_err(|_|AppError::bad("文件流读取失败"))?{
                    actual=actual.checked_add(chunk.len()as i64).ok_or_else(||AppError::bad("文件长度无效"))?;
                    if actual>ceiling{return Err(AppError(StatusCode::PAYLOAD_TOO_LARGE,"实际文件超过申报大小或上传配额".into()));}
                    let mut offset=0;
                    while offset<chunk.len(){let count=(CHUNK_BYTES as usize-buffer.len()).min(chunk.len()-offset);buffer.extend_from_slice(&chunk[offset..offset+count]);offset+=count;
                        if buffer.len()==CHUNK_BYTES as usize{write_part(&app,guard.session.as_ref().unwrap(),index,Body::from(std::mem::take(&mut buffer))).await?;index+=1;buffer=Vec::with_capacity(CHUNK_BYTES as usize);}
                    }
                }
                if actual<1{return Err(AppError::bad("不接收空文件"));}
                if declared.is_some_and(|size|size!=actual){return Err(AppError::bad("实际文件大小与申报不一致"));}
                shrink_session(&app,guard.session.as_mut().unwrap(),actual).await?;
                if !buffer.is_empty(){write_part(&app,guard.session.as_ref().unwrap(),index,Body::from(buffer)).await?;}
            }else{
                if filename.is_some(){return Err(AppError::bad("未知文件字段，请使用file或myfile"));}
                let mut value=Vec::new();
                while let Some(chunk)=tokio::time::timeout(Duration::from_secs(60),field.chunk()).await.map_err(|_|AppError(StatusCode::REQUEST_TIMEOUT,"表单读取超时".into()))?.map_err(|_|AppError::bad("表单字段无效"))?{if value.len()+chunk.len()>8192{return Err(AppError::bad("表单字段过长"));}value.extend_from_slice(&chunk);}
                fields.insert(key,String::from_utf8(value).map_err(|_|AppError::bad("表单字符无效"))?);
            }
        }
        if fields.get("pwd").is_some_and(|v|!v.is_empty())||fields.get("ispwd").is_some_and(|v|v=="1"){return Err(AppError::bad("请在上传完成后设置提取码"));}
        if fields.get("size").is_some_and(|v|v.parse::<i64>().ok()!=Some(actual)){return Err(AppError::bad("实际大小与表单申报不一致"));}
        let session=guard.session.as_mut().ok_or_else(||AppError::bad("请选择上传文件"))?;
        session.expected_sha256=normalize_digest(fields.get("sha256").cloned(),64)?;
        session.expected_md5=normalize_digest(fields.get("hash").cloned(),32)?;
        sqlx::query("UPDATE pan_upload_sessions SET expected_sha256=?,expected_md5=? WHERE upload_id=? AND status='open'")
            .bind(&session.expected_sha256).bind(&session.expected_md5).bind(&session.upload_id).execute(&app.pool).await?;
        let mut value=finish_upload(&app,session).await?;value["uploadId"]=json!(session.upload_id);Ok(value)
    }).await.map_err(|_|AppError(StatusCode::REQUEST_TIMEOUT,"直接上传超时，请使用分片接口重试".into()))?;
    match result{Ok(value)=>{guard.session=None;let upload_id=value["uploadId"].clone();let mut response=done(value);response["upload_id"]=upload_id;if let Some(token)=anonymous_token{response["upload_token"]=json!(token);}Ok(Json(response))},Err(error)=>{if let Some(session)=guard.session.take(){let _=close_session(&app,&session,"canceled").await;}Err(error)}}
}
async fn direct_limit(app:&App,headers:&HeaderMap)->Result<i64>{
    let quota=if headers.contains_key(header::AUTHORIZATION){let actor=bound_actor(app,headers).await?;actor.require("pan:file:upload")?;let identity=user_identity(&actor);ensure_account(app,&identity).await?;group_quota(app,&identity.principal).await?}
    else{if crate::env("RUSTPAN_ANONYMOUS_UPLOAD","false")!="true"{return Err(AppError(StatusCode::UNAUTHORIZED,"请登录后上传文件".into()));}
        sqlx::query_as::<_,GroupQuota>("SELECT group_id,name,enabled,allow_upload,allow_delete,allow_preview,max_file_bytes,max_storage_bytes,max_active_uploads,CAST(0 AS SIGNED) AS used_bytes,CAST(0 AS SIGNED) AS reserved_bytes FROM pan_file_groups WHERE group_id=2").fetch_one(&app.pool).await?};
    if quota.enabled!=1||quota.allow_upload!=1{return Err(AppError::forbidden());}
    let raw_limit=effective_file_limit(&quota);
    let cap=if raw_limit>0{raw_limit}else{crate::pan_storage::S3_OBJECT_LIMIT};
    let cap=if quota.max_storage_bytes>0{cap.min(quota.max_storage_bytes.saturating_sub(quota.used_bytes).saturating_sub(quota.reserved_bytes))}else{cap};
    if cap<1{return Err(AppError::bad("可用空间不足"));}Ok(cap)
}
pub(super) async fn shrink_session(app:&App,session:&mut Session,actual:i64)->Result<()>{
    let mut tx=app.pool.begin().await?;
    let budget:i64=sqlx::query_scalar("SELECT staging_reserved_bytes FROM pan_storage_budget WHERE budget_id=1 FOR UPDATE").fetch_one(&mut *tx).await?;
    sqlx::query("SELECT principal FROM pan_user_storage WHERE principal=? FOR UPDATE").bind(&session.principal).fetch_one(&mut *tx).await?;
    let current:Option<(String,i64,i64)>=sqlx::query_as("SELECT status,expected_bytes,staging_reserved_bytes FROM pan_upload_sessions WHERE upload_id=? FOR UPDATE").bind(&session.upload_id).fetch_optional(&mut *tx).await?;
    let (status,expected,reserved)=current.ok_or_else(AppError::missing)?;
    if status!="open"||actual<1||actual>expected{return Err(conflict("上传已取消或大小不一致"));}
    let difference=expected-actual;let count=((actual+session.chunk_bytes-1)/session.chunk_bytes)as i32;
    let staging_delta=if reserved>0{
        if budget<difference*2||reserved!=expected*2{return Err(conflict("暂存预算需要一致性修复"));}
        difference*2
    }else{0};
    sqlx::query("UPDATE pan_upload_sessions SET expected_bytes=?,part_count=?,staging_reserved_bytes=staging_reserved_bytes-? WHERE upload_id=?").bind(actual).bind(count).bind(staging_delta).bind(&session.upload_id).execute(&mut *tx).await?;
    sqlx::query("UPDATE pan_user_storage SET reserved_bytes=GREATEST(0,reserved_bytes-?) WHERE principal=?").bind(difference).bind(&session.principal).execute(&mut *tx).await?;
    if staging_delta>0{
        sqlx::query("UPDATE pan_storage_budget SET staging_reserved_bytes=staging_reserved_bytes-? WHERE budget_id=1").bind(staging_delta).execute(&mut *tx).await?;
    }
    tx.commit().await?;session.expected_bytes=actual;session.part_count=count;Ok(())
}

async fn owned_session(app:&App,headers:&HeaderMap,id:&str,md5:&str)->Result<String>{
    if !id.is_empty(){valid_id(id)?;return Ok(id.into());}
    let md5=normalize_digest(Some(md5.into()),32)?.ok_or_else(||AppError::bad("请提供upload_id或文件摘要"))?;
    let id:Option<String>=if headers.contains_key(header::AUTHORIZATION){
        let actor=bound_actor(app,headers).await?;
        actor.require("pan:file:upload")?;
        sqlx::query_scalar("SELECT upload_id FROM pan_upload_sessions WHERE user_id=? AND expected_md5=? AND expires_at>NOW() ORDER BY created_at DESC,upload_id DESC LIMIT 1")
            .bind(actor.id()).bind(&md5).fetch_optional(&app.pool).await?
    }else{
        let token=upload_token(headers).ok_or_else(AppError::missing)?;
        sqlx::query_scalar("SELECT upload_id FROM pan_upload_sessions WHERE user_id IS NULL AND token_hash=? AND expected_md5=? AND expires_at>NOW() ORDER BY created_at DESC,upload_id DESC LIMIT 1")
            .bind(token).bind(&md5).fetch_optional(&app.pool).await?
    };
    id.ok_or_else(AppError::missing)
}
fn done(result:Value)->Value{
    json!({"code":1,"msg":if result["contentAllowed"]==true{"上传完成"}else{"上传完成，文件访问受限"},"exists":0,"hash":result["md5"],"id":result["fileId"],"name":result["name"],"size":result["size"],"downurl":result["downloadUrl"].as_str().unwrap_or(""),"security_status":result["securityStatus"]})
}
