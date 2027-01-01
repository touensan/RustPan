//! RustPan account verification, external identities and bounded mail delivery.
//! Only sys_user.user_id is an authorization identity; email never assigns roles.
use crate::{App, AppError, Input, Result, auth, auth::Actor, data, db, extra, ok};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::{Aead, Payload}};
use axum::{Json, http::{HeaderValue, StatusCode, header}, response::{IntoResponse, Redirect, Response}};
use base64::{Engine, engine::general_purpose::STANDARD};
use rand::{Rng, RngCore};
use serde_json::{Value, json};
use sqlx::{MySql, Transaction};
use std::time::Duration;
use subtle::ConstantTimeEq;

fn reply(v: Value) -> Response { Json(v).into_response() }
fn setting_default(name: &str) -> Value {
    match name {
        "auth" => json!({"enabled":true,"allowRegister":false,"mode":"hybrid","apiUrl":"","appId":"","appKey":"","qqEnabled":false,"wxEnabled":false,"forceBindEmail":false,"rememberLoginDays":30}),
        "site" => json!({"contactEnabled":false,"contactTitle":"联系站长","contactText":"","contactEmail":"","contactUrl":"","contactQrUrl":"","termsText":"请勿上传违法、恶意或侵犯他人权利的内容。","privacyText":"账号与文件数据用于提供网盘服务。"}),
        _ => Value::Null,
    }
}
pub(crate) fn seal(app: &App, scope: &str, value: &Value) -> Result<String> {
    let mut nonce=[0u8;12]; rand::rngs::OsRng.fill_bytes(&mut nonce);
    let cipher=Aes256Gcm::new_from_slice(&app.key).map_err(|_| AppError::bad("配置加密失败"))?;
    let bytes=cipher.encrypt(Nonce::from_slice(&nonce),Payload{msg:value.to_string().as_bytes(),aad:scope.as_bytes()}).map_err(|_| AppError::bad("配置加密失败"))?;
    let mut out=nonce.to_vec(); out.extend(bytes); Ok(format!("enc:v1:{}",STANDARD.encode(out)))
}
pub(crate) fn unseal(app: &App, scope: &str, value: &str) -> Result<Value> {
    let raw=STANDARD.decode(value.strip_prefix("enc:v1:").ok_or_else(|| AppError::bad("私有配置格式无效"))?).map_err(|_| AppError::bad("私有配置格式无效"))?;
    if raw.len()<28 { return Err(AppError::bad("私有配置格式无效")); }
    let cipher=Aes256Gcm::new_from_slice(&app.key).map_err(|_| AppError::bad("私有配置不可用"))?;
    let clear=cipher.decrypt(Nonce::from_slice(&raw[..12]),Payload{msg:&raw[12..],aad:scope.as_bytes()}).map_err(|_| AppError::bad("私有配置不可用，请核对 APP_KEY"))?;
    serde_json::from_slice(&clear).map_err(|_| AppError::bad("私有配置格式无效"))
}
pub async fn settings(app: &App, name: &str, redact: bool) -> Result<Value> {
    let mut cfg=setting_default(name);
    if cfg.is_null() { return Err(AppError::missing()); }
    let row=db::one(&app.pool,"SELECT value_cipher FROM pan_account_setting WHERE setting_name=?",&[json!(name)]).await?;
    if let Some(cipher)=row["valueCipher"].as_str() {
        let saved=unseal(app,&format!("pan.setting.{name}"),cipher)?;
        for (k,v) in cfg.as_object_mut().unwrap() { if let Some(x)=saved.get(k) { *v=x.clone(); } }
    }
    if redact && !db::scalar(&cfg["appKey"]).is_empty() { cfg["appKey"]=json!("********"); }
    Ok(cfg)
}
/// Shared encrypted integration source for moderation and storage modules.
/// The returned value is private and must never be logged or returned publicly.
pub async fn integration_config(app: &App, key: &str) -> Result<Value> {
    if !["ai", "storage", "analytics"].contains(&key) { return Err(AppError::missing()); }
    let name=format!("integration.{key}");
    let row=db::one(&app.pool,"SELECT value_cipher FROM pan_account_setting WHERE setting_name=?",&[json!(name)]).await?;
    match row["valueCipher"].as_str() {
        Some(cipher)=>unseal(app,&format!("pan.setting.{name}"),cipher),
        None=>Ok(Value::Null),
    }
}
pub(crate) fn redact_integration(value: &mut Value) {
    match value {
        Value::Object(map)=>for(k,v)in map.iter_mut(){
            if ["apiKey","apiToken","secretAccessKey","accessKeyId","appKey","password","merchantKey"].contains(&k.as_str()) && v.is_string() && !db::scalar(v).is_empty(){*v=json!("********");}else{redact_integration(v);}
        },
        Value::Array(rows)=>for v in rows{redact_integration(v);},
        _=>{},
    }
}
fn preserve_masked(value: &mut Value, old: &Value) -> Result<()> {
    match value {
        Value::Object(map)=>for(k,v)in map.iter_mut(){
            if ["apiKey","apiToken","secretAccessKey","accessKeyId","appKey","password","merchantKey"].contains(&k.as_str()) {
                *v=extra::secret_input(v,&old[k])?;
            } else { preserve_masked(v,&old[k])?; }
        },
        Value::Array(rows)=>for v in rows.iter_mut(){
            let matched=old.as_array().and_then(|items|items.iter().find(|candidate|{
                ["legacyId","code"].iter().any(|key|!v[*key].is_null() && v[*key]==candidate[*key])
            })).cloned().unwrap_or(Value::Null);
            preserve_masked(v,&matched)?;
        },
        _=>{},
    }
    Ok(())
}
async fn save_integration(app: &App,a: &Actor,i: &Input,key: &str) -> Result<()> {
    a.require("pan:integration:config:edit")?;a.superuser()?;
    if !["ai","storage","analytics"].contains(&key) || !i.body.is_object() || i.body.to_string().len()>128*1024 {return Err(AppError::bad("集成配置类型或长度无效"));}
    let old=integration_config(app,key).await?;let mut value=i.body.clone();preserve_masked(&mut value,&old)?;
    if key=="ai"{
        let rows=value["providers"].as_array().ok_or_else(||AppError::bad("请配置模型接口列表"))?;
        if rows.len()>16{return Err(AppError::bad("最多配置16个模型接口"));}
        for row in rows{
            if row["enabled"]==true{
                remote_url(&db::scalar(&row["endpoint"]))?;
                if db::scalar(&row["apiKey"]).is_empty()||db::scalar(&row["model"]).is_empty(){return Err(AppError::bad("启用模型需配置凭据与模型名称"));}
            }
            if row["transcriptionEnabled"]==true{
                remote_url(&db::scalar(&row["transcriptionEndpoint"]))?;
                if db::scalar(&row["apiKey"]).is_empty()||db::scalar(&row["transcriptionModel"]).is_empty(){return Err(AppError::bad("启用音频转写需配置 HTTPS 转写地址、转写模型与凭据"));}
            }
        }
        value["blockOnFailure"]=json!(true);value["allProviderFailureAction"]=json!("retry_wait");value["mockMode"]=json!(false);value["workerConcurrency"]=json!(1);
    }else if key=="storage"{
        if value.get("quark").is_none(){value["quark"]=json!([])}
        let rows=value["r2"].as_array().ok_or_else(||AppError::bad("请配置存储实例列表"))?;
        if rows.len()>16{return Err(AppError::bad("最多配置16个存储实例"));}
        let mut ids=std::collections::HashSet::new();
        for row in rows{
            if db::num(&row["legacyId"])<1||!ids.insert(db::num(&row["legacyId"])){return Err(AppError::bad("存储实例需有不重复的正整数 legacyId"));}
            let prefix=db::scalar(&row["objectPrefix"]);
            let legacy=row["legacyReadOnly"]==true&&row["readOnly"]==true;
            if (!legacy&&!prefix.starts_with("rustpan/"))||prefix.trim_matches('/').is_empty()||prefix.starts_with('/')||prefix.trim_end_matches('/').split('/').any(|p|p.is_empty()||p=="."||p=="..")||prefix.contains(['\\','\0'])||prefix.len()>120||!prefix.is_ascii(){return Err(AppError::bad("仅明确只读历史来源允许旧对象前缀；新对象需使用 rustpan/ 路径"));}
            if row["enabled"]==true{remote_url(&db::scalar(&row["endpoint"]))?;if ["bucket","accessKeyId","secretAccessKey"].iter().any(|k|db::scalar(&row[*k]).is_empty()){return Err(AppError::bad("启用存储需配置桶与访问凭据"));}}
        }
        // A stable instance ID is a physical address. Credential rotation remains allowed;
        // a new endpoint/bucket/prefix must get a new ID and an explicit verified migration.
        if let Some(previous)=old["r2"].as_array(){for item in previous{
            let current=rows.iter().find(|r|r["legacyId"]==item["legacyId"]).ok_or_else(||AppError::bad("已有存储实例请停用保留，不能删除地址映射"))?;
            if ["endpoint","bucket","region","objectPrefix"].iter().any(|k|current[*k]!=item[*k]){return Err(AppError::bad("已有存储实例不能改地址；请新增实例并使用迁移队列"));}
            if (item["legacyReadOnly"]==true&&(current["legacyReadOnly"]!=true||current["readOnly"]!=true))||(item["publicExposure"]==true&&current["publicExposure"]!=true){return Err(AppError::bad("已知公开来源必须保留只读保护，请使用独立私有实例"));}
        }}
        let quark=value["quark"].as_array().ok_or_else(||AppError::bad("请配置夸克连接列表"))?;
        if quark.len()>16{return Err(AppError::bad("最多配置16个夸克连接"))}
        let mut quark_ids=std::collections::HashSet::new();
        for row in quark{
            if db::num(&row["legacyId"])<1||!quark_ids.insert(db::num(&row["legacyId"])){return Err(AppError::bad("夸克连接编号须为不重复的正整数"))}
            let prefix=db::scalar(&row["objectPrefix"]);
            if !prefix.starts_with("rustpan/")||prefix.len()>120||prefix.trim_end_matches('/').split('/').any(|p|p.is_empty()||p=="."||p==".."||!p.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b))){return Err(AppError::bad("夸克对象前缀须在 rustpan/ 目录下"))}
            if row["enabled"]==true{
                let endpoint=db::scalar(&row["endpoint"]);
                let url=reqwest::Url::parse(&endpoint).map_err(|_|AppError::bad("夸克WebDAV地址无效"))?;
                let local_private=url.scheme()=="http"&&url.host_str()==Some("127.0.0.1")&&url.port().is_some();
                if !local_private{remote_url(&endpoint)?;}
                if url.query().is_some()||url.fragment().is_some()||!url.username().is_empty()||url.password().is_some(){return Err(AppError::bad("夸克WebDAV地址不能包含凭据或查询参数"))}
                if db::scalar(&row["username"]).is_empty()||db::scalar(&row["password"]).is_empty(){return Err(AppError::bad("夸克 WebDAV 连接需要用户名和密码"))}
            }
        }
        if let Some(previous)=old["quark"].as_array(){for item in previous{
            let current=quark.iter().find(|r|r["legacyId"]==item["legacyId"]).ok_or_else(||AppError::bad("已有夸克连接请停用保留，不能删除地址映射"))?;
            if ["endpoint","objectPrefix"].iter().any(|k|current[*k]!=item[*k]){return Err(AppError::bad("已有夸克连接不能改地址；请新增连接并迁移"))}
            if item["readOnly"]==true&&current["readOnly"]!=true{return Err(AppError::bad("只读夸克连接不能解除保护"))}
        }}
    }else{
        let account=db::scalar(&value["accountId"]);
        let token=db::scalar(&value["apiToken"]);
        if account.len()!=32||!account.bytes().all(|b|b.is_ascii_hexdigit()){
            return Err(AppError::bad("Cloudflare账户ID格式无效"));
        }
        if value["enabled"]==true&&(token.len()<20||token.len()>256||!token.is_ascii()){
            return Err(AppError::bad("启用R2统计需配置有效的只读API令牌"));
        }
        let buckets=value["bucketNames"].as_array().ok_or_else(||AppError::bad("请配置R2存储桶列表"))?;
        if buckets.is_empty()||buckets.len()>8{return Err(AppError::bad("R2统计支持1至8个存储桶"));}
        let mut seen=std::collections::HashSet::new();
        for bucket in buckets{
            let name=db::scalar(bucket);
            if name.is_empty()||name.len()>63||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')||!seen.insert(name){return Err(AppError::bad("R2存储桶名称无效或重复"));}
        }
    }
    let name=format!("integration.{key}");let cipher=seal(app,&format!("pan.setting.{name}"),&value)?;
    db::exec(&app.pool,"INSERT INTO pan_account_setting (setting_name,value_cipher,updated_by) VALUES (?,?,?) ON DUPLICATE KEY UPDATE value_cipher=VALUES(value_cipher),updated_by=VALUES(updated_by)",&[json!(name),json!(cipher),json!(a.id())]).await?;Ok(())
}
fn email(value: &str) -> Result<String> {
    let s=value.trim().to_lowercase();
    if s.len()>191 || s.contains(['\r','\n']) || !s.is_ascii() || s.parse::<lettre::Address>().is_err() {
        return Err(AppError::bad("邮箱格式无效"));
    }
    Ok(s)
}
fn username(value: &str) -> Result<String> {
    let s=value.trim().to_lowercase();
    if !(3..=30).contains(&s.len()) || !s.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'_' || b==b'-' || b==b'.') || !s.as_bytes()[0].is_ascii_alphanumeric() || !s.as_bytes()[s.len()-1].is_ascii_alphanumeric() {
        return Err(AppError::bad("用户名需为 3–30 位字母、数字、下划线、点或短横线，首尾为字母或数字"));
    }
    Ok(s)
}
fn limited_text(i: &Input, key: &str, max: usize) -> Result<String> {
    let s=i.s(key).trim().to_owned();
    if s.chars().count()>max || s.contains('\0') { return Err(AppError::bad("字段内容过长或格式无效")); }
    Ok(s)
}
async fn rate(app: &App, i: &Input, kind: &str, subject: &str, captcha: bool) -> Result<()> {
    {
    let mut gates=app.gates.lock().unwrap();
    gates.rate(format!("pan:{kind}:ip:{}",i.ip),40)?;
    gates.rate(format!("pan:{kind}:subject:{}",auth::token_hash(subject)),10)?;
    }
    if captcha && app.captcha { auth::consume(app,&i.s("uuid"),&i.s("code")).await?; }
    Ok(())
}
fn login_allowed(cfg: &Value, registering: bool, oauth: bool) -> Result<()> {
    if cfg["enabled"]!=true || (registering && cfg["allowRegister"]!=true) || (!oauth && cfg["mode"]=="oauth_only") || (oauth && cfg["mode"]=="email_only") {
        return Err(AppError::bad("当前站点未开放该登录或注册方式"));
    }
    Ok(())
}
async fn hash_password(app: &App, value: String) -> Result<String> {
    let _permit=app.passwords.acquire().await.map_err(|_| AppError::bad("服务关闭中"))?;
    auth::hash_password(value).await
}
async fn verified_user(app: &App, address: &str) -> Result<Value> {
    db::one(&app.pool,"SELECT u.* FROM sys_user u JOIN pan_account_profile p ON p.user_id=u.user_id WHERE p.email=? AND p.email_verified=1 AND u.status='0' AND u.delete_time IS NULL",&[json!(address)]).await
}
pub async fn email_identity(app: &App,user_id: i64) -> Result<Value> {
    let value=db::one(&app.pool,"SELECT COALESCE(email,'') AS email,email_verified FROM pan_account_profile WHERE user_id=?",&[json!(user_id)]).await?;
    Ok(if value.is_null(){json!({"email":"","emailVerified":0})}else{value})
}
async fn session(app: &App, user_id: i64, i: &Input) -> Result<Response> {
    let token=auth::random_hex(32);
    let user=db::one(&app.pool,"SELECT user_id FROM sys_user WHERE user_id=? AND status='0' AND delete_time IS NULL",&[json!(user_id)]).await?;
    if user.is_null() { return Err(AppError::forbidden()); }
    let cfg=settings(app,"auth",false).await?;
    let minutes=if i.value("rememberMe")==true {db::num(&cfg["rememberLoginDays"]).clamp(1,365)*1440}else{app.token_minutes};
    let mut tx=app.pool.begin().await?;
    db::query("DELETE FROM sys_access_token WHERE expires_at<=NOW()",&[]).execute(&mut *tx).await?;
    db::query("INSERT INTO sys_access_token (user_id,token_hash,ip,browser,expires_at) VALUES (?,?,?,?,DATE_ADD(NOW(),INTERVAL ? MINUTE))",&[json!(user_id),json!(auth::token_hash(&token)),json!(i.ip),json!(i.headers.get("user-agent").and_then(|v|v.to_str().ok()).unwrap_or("").chars().take(255).collect::<String>()),json!(minutes)]).execute(&mut *tx).await?;
    db::query("UPDATE sys_user SET login_ip=?,login_date=NOW() WHERE user_id=?",&[json!(i.ip),json!(user_id)]).execute(&mut *tx).await?;
    tx.commit().await?;
    let mut response=reply(json!({"code":200,"msg":"登录成功","token":token,"expiresInSeconds":minutes*60}));
    let clear=format!("pan_paid_user=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{}",if app.url.starts_with("https://"){"; Secure"}else{""});
    response.headers_mut().append(axum::http::header::SET_COOKIE,axum::http::HeaderValue::from_str(&clear).map_err(|_|AppError::bad("登录响应无效"))?);
    Ok(response)
}
fn code_hash(app: &App, address: &str, purpose: &str, uid: i64, code: &str) -> String {
    auth::token_hash(&format!("{}:{address}:{purpose}:{uid}:{code}",hex::encode(app.key)))
}
async fn check_code(tx: &mut Transaction<'_,MySql>,app: &App,address: &str,purpose: &str,uid: i64,code: &str) -> Result<Option<String>> {
    let row=db::query("SELECT challenge_id,code_hash,attempts FROM pan_email_challenge WHERE email=? AND purpose=? AND user_id=? AND consumed_at IS NULL AND expires_at>NOW() ORDER BY created_at DESC,challenge_id DESC LIMIT 1 FOR UPDATE",&[json!(address),json!(purpose),json!(uid)]).fetch_optional(&mut **tx).await?.map(db::row).transpose()?.unwrap_or(Value::Null);
    if row.is_null() || db::num(&row["attempts"])>=5 { return Ok(None); }
    db::query("UPDATE pan_email_challenge SET attempts=attempts+1 WHERE challenge_id=?",&[row["challengeId"].clone()]).execute(&mut **tx).await?;
    let expected=code_hash(app,address,purpose,uid,code);
    if bool::from(expected.as_bytes().ct_eq(db::scalar(&row["codeHash"]).as_bytes())) { Ok(Some(db::scalar(&row["challengeId"]))) } else { Ok(None) }
}
async fn consume(tx: &mut Transaction<'_,MySql>, id: &str) -> Result<()> {
    db::query("UPDATE pan_email_challenge SET consumed_at=NOW() WHERE challenge_id=?",&[json!(id)]).execute(&mut **tx).await?; Ok(())
}
fn bad_code() -> AppError { AppError::bad("验证码无效或已过期，请重新获取") }
async fn queue_code(app: &App,address: &str,purpose: &str,uid: i64) -> Result<()> {
    let cfg=extra::settings(app,"mail",false).await?;
    if cfg["enabled"]!=true { return Err(AppError::bad("邮箱验证服务暂不可用")); }
    crate::mail::validate(&cfg)?;
    let template=db::one(&app.pool,"SELECT subject,body FROM pan_mail_template WHERE code='verify_code' AND enabled=1",&[]).await?;
    if template.is_null() { return Err(AppError::bad("验证码邮件模板未启用")); }
    let code=format!("{:06}",rand::rngs::OsRng.gen_range(0..1_000_000));
    let action=match purpose {"register"=>"注册账号","reset"=>"找回密码","change_old"=>"验证当前邮箱",_=>"绑定新邮箱"};
    let render=|v:&Value|db::scalar(v).replace("{{site}}","RustPan").replace("{{action}}",action).replace("{{code}}",&code);
    let payload=seal(app,"pan.mail",&json!({"to":address,"subject":render(&template["subject"]),"body":render(&template["body"])}))?;
    let mut tx=app.pool.begin().await?;
    db::query("SELECT setting_name FROM pan_account_setting WHERE setting_name='mail_queue_guard' FOR UPDATE",&[]).fetch_one(&mut *tx).await?;
    let n:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_mail_outbox WHERE status IN ('pending','processing')").fetch_one(&mut *tx).await?;
    if n>=1000 { return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"邮件队列繁忙，请稍后再试".into())); }
    let recent:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_email_challenge WHERE email=? AND created_at>DATE_SUB(NOW(),INTERVAL 60 SECOND)").bind(address).fetch_one(&mut *tx).await?;
    if recent>0 { return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"请等待 60 秒后重新发送".into())); }
    db::query("UPDATE pan_email_challenge SET consumed_at=NOW() WHERE email=? AND purpose=? AND user_id=? AND consumed_at IS NULL",&[json!(address),json!(purpose),json!(uid)]).execute(&mut *tx).await?;
    db::query("INSERT INTO pan_email_challenge (challenge_id,user_id,email,purpose,code_hash,expires_at) VALUES (?,?,?,?,?,DATE_ADD(NOW(),INTERVAL 15 MINUTE))",&[json!(auth::random_hex(16)),json!(uid),json!(address),json!(purpose),json!(code_hash(app,address,purpose,uid,&code))]).execute(&mut *tx).await?;
    db::query("INSERT INTO pan_mail_outbox (user_id,purpose,payload_cipher) VALUES (?,?,?)",&[json!(uid),json!(purpose),json!(payload)]).execute(&mut *tx).await?;
    tx.commit().await?; Ok(())
}
pub(crate) async fn queue_message_tx(app:&App,tx:&mut Transaction<'_,MySql>,user_id:i64,purpose:&str,to:&str,subject:&str,body:&str)->Result<i64>{
    if purpose.is_empty()||purpose.len()>40||!purpose.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err(AppError::bad("邮件用途无效"))}
    to.parse::<lettre::Address>().map_err(|_|AppError::bad("收件人邮箱无效"))?;
    if subject.is_empty()||subject.len()>200||subject.contains(['\r','\n'])||body.len()>100_000{return Err(AppError::bad("邮件主题或正文无效"))}
    let payload=seal(app,"pan.mail",&json!({"to":to,"subject":subject,"body":body}))?;
    db::query("SELECT setting_name FROM pan_account_setting WHERE setting_name='mail_queue_guard' FOR UPDATE",&[]).fetch_one(&mut **tx).await?;
    let pending:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_mail_outbox WHERE status IN ('pending','processing')").fetch_one(&mut **tx).await?;
    if pending>=1000{return Err(AppError(StatusCode::TOO_MANY_REQUESTS,"邮件队列繁忙，请稍后再试".into()))}
    let result=db::query("INSERT INTO pan_mail_outbox (user_id,purpose,payload_cipher) VALUES (?,?,?)",&[json!(user_id),json!(purpose),json!(payload)]).execute(&mut **tx).await?;
    Ok(result.last_insert_id() as i64)
}
async fn common_role(tx: &mut Transaction<'_,MySql>, uid: i64) -> Result<()> {
    let id:Option<i64>=sqlx::query_scalar("SELECT CAST(role_id AS SIGNED) FROM sys_role WHERE role_key='common' AND status='0' AND delete_time IS NULL LIMIT 1").fetch_optional(&mut **tx).await?;
    let id=id.ok_or_else(||AppError::bad("默认用户角色尚未配置"))?;
    db::query("INSERT INTO sys_user_role (user_id,role_id) VALUES (?,?)",&[json!(uid),json!(id)]).execute(&mut **tx).await?; Ok(())
}

pub async fn public_api(app: &App,i: &Input) -> Result<Option<Response>> {
    let response=match (i.method.as_str(),i.path.as_str()) {
        ("GET","pan/site/config") => {
            let cfg=settings(app,"auth",false).await?;
            let site=extra::settings(app,"site",true).await?;
            let mut contact=settings(app,"site",true).await?;
            if contact["contactEnabled"]!=true{for key in ["contactText","contactEmail","contactUrl","contactQrUrl"]{contact[key]=json!("");}}
            let oauth_ready=!db::scalar(&cfg["apiUrl"]).is_empty() && !db::scalar(&cfg["appId"]).is_empty() && !db::scalar(&cfg["appKey"]).is_empty();
            reply(data(json!({"site":site,"contact":contact,"auth":{"enabled":cfg["enabled"],"allowRegister":cfg["allowRegister"],"mode":cfg["mode"],"qqEnabled":oauth_ready && cfg["qqEnabled"]==true,"wxEnabled":oauth_ready && cfg["wxEnabled"]==true,"forceBindEmail":cfg["forceBindEmail"],"passwordMinLength":12}})))
        }
        ("POST","pan/auth/login") | ("POST","login") => {
            let cfg=settings(app,"auth",false).await?;
            let account=i.s("username").trim().to_lowercase();
            if account.is_empty() || account.len()>191 { return Err(AppError::bad("请输入用户名或邮箱")); }
            rate(app,i,"login",&account,true).await?;
            let user=if account.contains('@') { verified_user(app,&email(&account)?).await? } else {auth::login_user(app,&account).await?};
            // Site member login switches must not lock out the bootstrap operator.
            if db::num(&user["userId"])!=1 {login_allowed(&cfg,false,false)?;}
            let hash=if user.is_null(){"$2b$12$LQv3c1yqBWVHxkd0LHAkCOYz6TtxmGsPPoYuFKRH9yJb3OWcxab2u".into()}else{db::scalar(&user["password"])};
            let valid=auth::verify(app,i.s("password"),hash).await? && !user.is_null();
            db::exec(&app.pool,"INSERT INTO sys_logininfor (user_name,ipaddr,status,msg,browser) VALUES (?,?,?,?,?)",&[json!(if account.contains('@'){"email-login"}else{account.as_str()}),json!(i.ip),json!(if valid{"0"}else{"1"}),json!(if valid{"登录成功"}else{"用户名或密码错误"}),json!("RustPan")]).await?;
            if !valid { return Err(AppError::bad("用户名或密码错误")); }
            app.gates.lock().unwrap().clear_rate(&format!("pan:login:subject:{}",auth::token_hash(&account)));
            session(app,db::num(&user["userId"]),i).await?
        }
        ("POST","pan/auth/email-code") => {
            let address=email(&i.s("email"))?; let purpose=i.s("purpose");
            if !["register","reset"].contains(&purpose.as_str()) {return Err(AppError::bad("验证用途无效"));}
            login_allowed(&settings(app,"auth",false).await?,purpose=="register",false)?;
            rate(app,i,"email-send",&address,true).await?;
            if purpose=="reset" {
                let user=verified_user(app,&address).await?;
                if !user.is_null(){queue_code(app,&address,&purpose,db::num(&user["userId"])).await?;}
            } else {queue_code(app,&address,&purpose,0).await?;}
            reply(json!({"code":200,"msg":"如果该邮箱可以接收此验证，邮件将发送，请稍后查收"}))
        }
        ("POST","pan/auth/register") | ("POST","register") => {
            login_allowed(&settings(app,"auth",false).await?,true,false)?;
            let address=email(&i.s("email"))?; let name=username(&i.s("username"))?;
            rate(app,i,"register",&address,false).await?;
            let password=hash_password(app,i.s("password")).await?;
            let mut tx=app.pool.begin().await?;
            let challenge=check_code(&mut tx,app,&address,"register",0,&i.s("emailCode")).await?;
            let Some(challenge)=challenge else {tx.commit().await?;return Err(bad_code());};
            let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_user WHERE LOWER(email)=? AND email<>''").bind(&address).fetch_one(&mut *tx).await?;
            if count>0 {return Err(AppError::bad("该邮箱已被使用"));}
            let alias:Option<i64>=sqlx::query_scalar("SELECT user_id FROM pan_legacy_login_alias WHERE alias=?").bind(&name).fetch_optional(&mut *tx).await?;
            if alias.is_some(){return Err(AppError::bad("该用户名已被历史账号保留"));}
            let uid=db::query("INSERT INTO sys_user (user_name,nick_name,email,password,create_by) VALUES (?,?,?,?,'register')",&[json!(name),json!(name),json!(address),json!(password)]).execute(&mut *tx).await?.last_insert_id() as i64;
            db::query("INSERT INTO pan_account_profile (user_id,email,email_verified) VALUES (?,?,1)",&[json!(uid),json!(address)]).execute(&mut *tx).await?;
            common_role(&mut tx,uid).await?; consume(&mut tx,&challenge).await?; tx.commit().await?;
            session(app,uid,i).await?
        }
        ("POST","pan/auth/reset-password") => {
            login_allowed(&settings(app,"auth",false).await?,false,false)?;
            let address=email(&i.s("email"))?;rate(app,i,"reset",&address,false).await?;
            let user=verified_user(app,&address).await?;
            if user.is_null(){return Err(bad_code());}
            let uid=db::num(&user["userId"]);let password=hash_password(app,i.s("password")).await?;
            let mut tx=app.pool.begin().await?;
            let current:Option<String>=sqlx::query_scalar("SELECT email FROM pan_account_profile WHERE user_id=? AND email_verified=1 FOR UPDATE").bind(uid).fetch_optional(&mut *tx).await?;
            if current.as_deref()!=Some(address.as_str()){return Err(bad_code());}
            let challenge=check_code(&mut tx,app,&address,"reset",uid,&i.s("emailCode")).await?;
            let Some(challenge)=challenge else {tx.commit().await?;return Err(bad_code());};
            db::query("UPDATE sys_user SET password=?,update_time=NOW() WHERE user_id=?",&[json!(password),json!(uid)]).execute(&mut *tx).await?;
            db::query("DELETE FROM sys_access_token WHERE user_id=?",&[json!(uid)]).execute(&mut *tx).await?;
            consume(&mut tx,&challenge).await?;tx.commit().await?;reply(json!({"code":200,"msg":"密码已更新，请重新登录"}))
        }
        ("POST","pan/auth/oauth/start") => oauth_start(app,i).await?,
        ("GET","pan/auth/oauth/callback") => oauth_callback(app,i).await?,
        ("POST","pan/auth/oauth/exchange") => {
            rate(app,i,"oauth-exchange",&i.ip,false).await?;
            let code=i.s("exchangeCode");if code.len()!=64{return Err(AppError::bad("登录兑换码无效"));}
            let mut tx=app.pool.begin().await?;
            let row=db::query("SELECT user_id,state_hash FROM pan_oauth_state WHERE exchange_hash=? AND state_hash=? AND expires_at>NOW() AND user_id IS NOT NULL FOR UPDATE",&[json!(auth::token_hash(&code)),json!(auth::token_hash(&cookie(i)))]).fetch_optional(&mut *tx).await?.map(db::row).transpose()?.unwrap_or(Value::Null);
            if row.is_null(){return Err(AppError::bad("登录兑换码无效或已使用"));}
            db::query("DELETE FROM pan_oauth_state WHERE state_hash=?",&[row["stateHash"].clone()]).execute(&mut *tx).await?;tx.commit().await?;
            let mut response=session(app,db::num(&row["userId"]),i).await?;
            response.headers_mut().insert(header::SET_COOKIE,state_cookie(app,"",0)?);response
        }
        _ => return Ok(None),
    };
    Ok(Some(response))
}

async fn profile(app: &App,a: &Actor) -> Result<Value> {
    let p=db::one(&app.pool,"SELECT u.user_id,u.user_name,u.nick_name,u.avatar,COALESCE(p.email,'') AS email,COALESCE(p.email_verified,0) AS email_verified,COALESCE(p.locale,'zh-CN') AS locale FROM sys_user u LEFT JOIN pan_account_profile p ON p.user_id=u.user_id WHERE u.user_id=?",&[json!(a.id())]).await?;
    let ids=db::rows(&app.pool,"SELECT provider FROM pan_oauth_identity WHERE user_id=? ORDER BY provider",&[json!(a.id())]).await?;
    let cfg=settings(app,"auth",false).await?;
    let binding_required=cfg["forceBindEmail"]==true && !a.admin() && !ids.is_empty() && db::num(&p["emailVerified"])!=1;
    let mut out=p;out["oauthProviders"]=json!(ids);out["emailBindingRequired"]=json!(binding_required);Ok(out)
}
/// Call for protected business operations, while allowing profile/email binding,
/// getInfo/getRouters and logout so an OAuth user can finish account setup.
pub async fn require_bound_email(app: &App,a: &Actor) -> Result<()> {
    if a.admin(){return Ok(());}
    let cfg=settings(app,"auth",false).await?;
    if cfg["forceBindEmail"]!=true{return Ok(());}
    let row=db::one(&app.pool,"SELECT COUNT(*) AS count FROM pan_oauth_identity i LEFT JOIN pan_account_profile p ON p.user_id=i.user_id WHERE i.user_id=? AND COALESCE(p.email_verified,0)<>1",&[json!(a.id())]).await?;
    if db::num(&row["count"])>0{return Err(AppError(StatusCode::PRECONDITION_REQUIRED,"请先在账户设置中验证并绑定邮箱".into()));}
    Ok(())
}
pub async fn handle(app: &App,a: &Actor,i: &Input) -> Result<Option<Response>> {
    if i.method.as_str()=="DELETE" {
        if let Some(provider)=i.path.strip_prefix("pan/account/oauth/") {
            if !["qq","wx"].contains(&provider){return Err(AppError::missing());}
            return Ok(Some(oauth_unlink(app,a,i,provider).await?));
        }
    }
    if let Some(key)=i.path.strip_prefix("pan/manage/integrations/") {
        if !["ai","storage","analytics"].contains(&key){return Ok(None);}
        return match i.method.as_str(){
            "GET"=>{
                a.require("pan:integration:config:view")?;
                a.superuser()?;
                let mut config=integration_config(app,key).await?;
                redact_integration(&mut config);
                Ok(Some(reply(data(config))))
            },
            "PUT"=>{save_integration(app,a,i,key).await?;Ok(Some(reply(ok())))},
            _=>Ok(None),
        };
    }
    let response=match (i.method.as_str(),i.path.as_str()) {
        ("POST","pan/account/oauth/start")=>oauth_start_for(app,i,Some(a)).await?,
        ("GET","pan/account/profile")=>reply(data(profile(app,a).await?)),
        ("PUT","pan/account/profile")=>{
            let name=limited_text(i,"nickName",30)?;if name.is_empty(){return Err(AppError::bad("昵称不能为空"));}
            let locale=match i.s("locale").as_str(){"en-US"=>"en-US",_=>"zh-CN"};
            let avatar=limited_text(i,"avatar",100)?;
            if !avatar.is_empty() && (!avatar.starts_with("/uploads/") || avatar.contains("..") || avatar.contains(['?','#','\\'])){return Err(AppError::bad("请使用本站上传的头像"));}
            let mut tx=app.pool.begin().await?;
            db::query("UPDATE sys_user SET nick_name=?,avatar=?,update_time=NOW() WHERE user_id=?",&[json!(name),json!(avatar),json!(a.id())]).execute(&mut *tx).await?;
            db::query("INSERT INTO pan_account_profile (user_id,locale) VALUES (?,?) ON DUPLICATE KEY UPDATE locale=VALUES(locale)",&[json!(a.id()),json!(locale)]).execute(&mut *tx).await?;
            tx.commit().await?;reply(ok())
        }
        ("POST","pan/account/password")=>{
            rate(app,i,"password",&a.id().to_string(),false).await?;
            if !auth::verify(app,i.s("oldPassword"),db::scalar(&a.user["password"])).await?{return Err(AppError::bad("当前密码错误"));}
            let hash=hash_password(app,i.s("newPassword")).await?;
            let mut tx=app.pool.begin().await?;
            db::query("UPDATE sys_user SET password=?,update_time=NOW() WHERE user_id=?",&[json!(hash),json!(a.id())]).execute(&mut *tx).await?;
            db::query("DELETE FROM sys_access_token WHERE user_id=?",&[json!(a.id())]).execute(&mut *tx).await?;
            tx.commit().await?;reply(json!({"code":200,"msg":"密码已修改，请重新登录"}))
        }
        ("POST","pan/account/email-code")=>{
            let purpose=i.s("purpose");if !["change_old","change_new"].contains(&purpose.as_str()){return Err(AppError::bad("验证用途无效"));}
            let p=profile(app,a).await?;
            let address=if purpose=="change_old"{email(&db::scalar(&p["email"]))?}else{email(&i.s("email"))?};
            rate(app,i,"email-send",&address,false).await?;
            queue_code(app,&address,&purpose,a.id()).await?;reply(json!({"code":200,"msg":"验证码已加入发送队列"}))
        }
        ("POST","pan/account/email")=>{
            let address=email(&i.s("email"))?;rate(app,i,"email-bind",&a.id().to_string(),false).await?;
            let mut tx=app.pool.begin().await?;
            db::query("INSERT IGNORE INTO pan_account_profile (user_id) VALUES (?)",&[json!(a.id())]).execute(&mut *tx).await?;
            let p=db::row(db::query("SELECT email,email_verified FROM pan_account_profile WHERE user_id=? FOR UPDATE",&[json!(a.id())]).fetch_one(&mut *tx).await?)?;
            let old=db::scalar(&p["email"]);
            if old==address{return Err(AppError::bad("新旧邮箱相同"));}
            let old_id=if !old.is_empty(){
                let c=check_code(&mut tx,app,&old,"change_old",a.id(),&i.s("oldCode")).await?;
                let Some(c)=c else{tx.commit().await?;return Err(bad_code());};Some(c)
            }else{None};
            let c=check_code(&mut tx,app,&address,"change_new",a.id(),&i.s("newCode")).await?;
            let Some(c)=c else{tx.commit().await?;return Err(bad_code());};
            let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_user WHERE LOWER(email)=? AND user_id<>?").bind(&address).bind(a.id()).fetch_one(&mut *tx).await?;
            if count>0{return Err(AppError::bad("邮箱已被其他账号使用"));}
            db::query("UPDATE pan_account_profile SET email=?,email_verified=1 WHERE user_id=?",&[json!(address),json!(a.id())]).execute(&mut *tx).await?;
            db::query("UPDATE sys_user SET email=?,update_time=NOW() WHERE user_id=?",&[json!(address),json!(a.id())]).execute(&mut *tx).await?;
            db::query("UPDATE pan_email_challenge SET consumed_at=NOW() WHERE user_id=? AND email=? AND consumed_at IS NULL",&[json!(a.id()),json!(old)]).execute(&mut *tx).await?;
            db::query("DELETE FROM sys_access_token WHERE user_id=? AND token_hash<>?",&[json!(a.id()),json!(auth::token_hash(&auth::bearer(&i.headers)))]).execute(&mut *tx).await?;
            if let Some(old_id)=old_id{consume(&mut tx,&old_id).await?;}consume(&mut tx,&c).await?;tx.commit().await?;reply(ok())
        }
        ("GET","pan/manage/auth-config")|("GET","pan/manage/site-config")=>{
            a.require("pan:account:config:view")?;reply(data(settings(app,if i.path.ends_with("auth-config"){"auth"}else{"site"},true).await?))
        }
        ("PUT","pan/manage/auth-config")|("PUT","pan/manage/site-config")=>{
            a.require("pan:account:config:edit")?;a.superuser()?;
            let name=if i.path.ends_with("auth-config"){"auth"}else{"site"};save_setting(app,a,i,name).await?;reply(ok())
        }
        ("GET","pan/manage/mail/templates")=>{
            a.require("pan:mail:list")?;reply(data(json!(db::rows(&app.pool,"SELECT code,subject,body,enabled,updated_at FROM pan_mail_template ORDER BY code LIMIT 100",&[]).await?)))
        }
        ("POST","pan/manage/mail/templates")|("PUT","pan/manage/mail/templates")=>{
            a.require("pan:mail:edit")?;
            let code=limited_text(i,"templateCode",40)?;
            if code.is_empty()||!code.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'_'){return Err(AppError::bad("模板标识无效"));}
            let subject=limited_text(i,"subject",160)?;let body=limited_text(i,"body",16000)?;
            if subject.is_empty()||subject.contains(['\r','\n'])||body.is_empty(){return Err(AppError::bad("模板主题与正文不能为空，主题不能换行"));}
            if code=="verify_code" && !body.contains("{{code}}") {return Err(AppError::bad("验证码模板必须包含 {{code}}"));}
            db::exec(&app.pool,"INSERT INTO pan_mail_template (code,subject,body,enabled) VALUES (?,?,?,?) ON DUPLICATE KEY UPDATE subject=VALUES(subject),body=VALUES(body),enabled=VALUES(enabled)",&[json!(code),json!(subject),json!(body),json!(i.value("enabled")==true)]).await?;reply(ok())
        }
        ("GET","pan/manage/mail/logs")=>{
            a.require("pan:mail:list")?;
            let limit=i.s("pageSize").parse::<i64>().unwrap_or(20).clamp(5,100);let page=i.s("pageNum").parse::<i64>().unwrap_or(1).clamp(1,10000);
            let rows=db::rows(&app.pool,"SELECT mail_id,user_id,purpose,status,attempts,last_error,sent_at,created_at FROM pan_mail_outbox ORDER BY mail_id DESC LIMIT ? OFFSET ?",&[json!(limit),json!((page-1)*limit)]).await?;
            let total=db::one(&app.pool,"SELECT COUNT(*) AS total FROM pan_mail_outbox",&[]).await?;
            reply(json!({"code":200,"rows":rows,"total":total["total"]}))
        }
        _=>return Ok(None),
    };Ok(Some(response))
}

fn remote_url(value: &str) -> Result<reqwest::Url> {
    let u=reqwest::Url::parse(value).map_err(|_|AppError::bad("接口地址无效"))?;
    let local=crate::env("RUOYI_TEST_MODE","false")=="true" && [Some("127.0.0.1"),Some("localhost"),Some("[::1]")].contains(&u.host_str());
    if (u.scheme()!="https" && !(local && u.scheme()=="http")) || u.host_str().is_none() || !u.username().is_empty() || u.password().is_some() || u.fragment().is_some(){return Err(AppError::bad("外部接口必须使用不含凭据的 HTTPS 地址"));}
    Ok(u)
}
async fn save_setting(app: &App,a: &Actor,i: &Input,name: &str) -> Result<()> {
    let mut cfg=settings(app,name,false).await?;
    for (k,v) in cfg.as_object_mut().unwrap(){
        if let Some(next)=i.body.get(k){
            if next.to_string().len()>16000 || (v.is_boolean() && !next.is_boolean()) || (v.is_string() && !next.is_string()) || (v.is_number() && !next.is_number()){return Err(AppError::bad("配置类型或长度错误"));}
            if k=="appKey" {*v=extra::secret_input(next,v)?;}else{*v=next.clone();}
        }
    }
    if name=="auth"{
        if !["hybrid","email_only","oauth_only"].contains(&db::scalar(&cfg["mode"]).as_str()){return Err(AppError::bad("认证模式无效"));}
        cfg["rememberLoginDays"]=json!(db::num(&cfg["rememberLoginDays"]).clamp(1,365));
        if cfg["qqEnabled"]==true || cfg["wxEnabled"]==true{
            remote_url(&db::scalar(&cfg["apiUrl"]))?;
            if db::scalar(&cfg["appId"]).is_empty()||db::scalar(&cfg["appKey"]).is_empty(){return Err(AppError::bad("启用快捷登录前请配置应用凭据"));}
        }
    }else{
        for key in ["contactUrl","contactQrUrl"]{let url=db::scalar(&cfg[key]);if !url.is_empty(){remote_url(&url)?;}}
        if !db::scalar(&cfg["contactEmail"]).is_empty(){email(&db::scalar(&cfg["contactEmail"]))?;}
    }
    let value=seal(app,&format!("pan.setting.{name}"),&cfg)?;
    db::exec(&app.pool,"INSERT INTO pan_account_setting (setting_name,value_cipher,updated_by) VALUES (?,?,?) ON DUPLICATE KEY UPDATE value_cipher=VALUES(value_cipher),updated_by=VALUES(updated_by)",&[json!(name),json!(value),json!(a.id())]).await?;Ok(())
}
async fn oauth_request(cfg: &Value, values: &[(&str,String)]) -> Result<Value> {
    let client=reqwest::Client::builder().timeout(Duration::from_secs(15)).connect_timeout(Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none()).build().map_err(|_|AppError::bad("登录接口初始化失败"))?;
    // The existing aggregate provider uses GET /connect.php, with the configured
    // URL naming its base directory. Requests and errors must not log the query.
    let mut endpoint=remote_url(&db::scalar(&cfg["apiUrl"]))?;
    if !endpoint.path().ends_with("/connect.php") {
        let path=format!("{}/connect.php",endpoint.path().trim_end_matches('/'));
        endpoint.set_path(&path);
    }
    endpoint.set_query(None);
    let mut resp=client.get(endpoint).query(values).send().await.map_err(|_|AppError::bad("快捷登录服务暂不可用"))?;
    if !resp.status().is_success(){return Err(AppError::bad("快捷登录服务暂不可用"));}
    let mut body=Vec::new();while let Some(chunk)=resp.chunk().await.map_err(|_|AppError::bad("快捷登录响应失败"))?{if body.len()+chunk.len()>64*1024{return Err(AppError::bad("快捷登录响应超限"));}body.extend(chunk);}
    let value:Value=serde_json::from_slice(&body).map_err(|_|AppError::bad("快捷登录响应格式无效"))?;
    if db::num(&value["code"])!=0 || value.get("code").is_none(){return Err(AppError::bad("快捷登录服务拒绝请求"));}Ok(value)
}
fn oauth_avatar(value: &Value) -> Option<String> {
    ["faceimg","avatar","headimgurl"].into_iter().find_map(|key|{
        let raw=value.get(key)?.as_str()?.trim();
        if raw.is_empty() || raw.len()>100{return None;}
        let url=reqwest::Url::parse(raw).ok()?;
        if url.scheme()=="https" && url.host_str().is_some() && url.username().is_empty() && url.password().is_none() && url.fragment().is_none(){Some(raw.to_owned())}else{None}
    })
}
fn oauth_provider(i: &Input,cfg: &Value) -> Result<String> {
    let provider=if i.s("provider").is_empty(){i.s("type")}else{i.s("provider")};
    if !(provider=="qq" && cfg["qqEnabled"]==true || provider=="wx" && cfg["wxEnabled"]==true){return Err(AppError::bad("该快捷登录渠道未启用"));}Ok(provider)
}
fn state_cookie(app: &App,value: &str,seconds: i32) -> Result<HeaderValue> {
    HeaderValue::from_str(&format!("rustpan_oauth_state={value}; Path=/api/pan/auth/oauth; Max-Age={seconds}; HttpOnly; SameSite=Lax{}",if app.url.starts_with("https://"){"; Secure"}else{""})).map_err(|_|AppError::bad("登录状态无效"))
}
fn cookie(i: &Input) -> String {
    i.headers.get(header::COOKIE).and_then(|v|v.to_str().ok()).unwrap_or("").split(';').find_map(|x|x.trim().strip_prefix("rustpan_oauth_state=")).unwrap_or("").to_owned()
}
async fn oauth_start(app: &App,i: &Input) -> Result<Response> {
    oauth_start_for(app,i,None).await
}
async fn oauth_start_for(app: &App,i: &Input,actor: Option<&Actor>) -> Result<Response> {
    let cfg=settings(app,"auth",false).await?;login_allowed(&cfg,false,true)?;
    let provider=oauth_provider(i,&cfg)?;rate(app,i,"oauth-start",&i.ip,false).await?;
    let state=auth::random_hex(32);
    let resp=oauth_request(&cfg,&[("act","login".into()),("appid",db::scalar(&cfg["appId"])),("appkey",db::scalar(&cfg["appKey"])),("type",provider.clone()),("redirect_uri",format!("{}/api/pan/auth/oauth/callback",app.url)),("state",state.clone())]).await?;
    let url=db::scalar(&resp["url"]);remote_url(&url)?;
    db::exec(&app.pool,"INSERT INTO pan_oauth_state (state_hash,provider,expires_at,link_user_id,link_token_hash) VALUES (?,?,DATE_ADD(NOW(),INTERVAL 10 MINUTE),?,?)",&[json!(auth::token_hash(&state)),json!(provider),actor.map(|a|json!(a.id())).unwrap_or(Value::Null),actor.map(|_|json!(auth::token_hash(&auth::bearer(&i.headers)))).unwrap_or(Value::Null)]).await?;
    let mut response=reply(data(json!({"url":url})));response.headers_mut().insert(header::SET_COOKIE,state_cookie(app,&state,600)?);Ok(response)
}
async fn oauth_callback(app: &App,i: &Input) -> Result<Response> {
    let cfg=settings(app,"auth",false).await?;login_allowed(&cfg,false,true)?;
    let provider=oauth_provider(i,&cfg)?;let state=i.s("state");let code=i.s("code");
    if state.len()!=64 || code.is_empty() || code.len()>2048 || !bool::from(state.as_bytes().ct_eq(cookie(i).as_bytes())){return Err(AppError::bad("快捷登录状态无效或已过期"));}
    let changed=db::query("UPDATE pan_oauth_state SET claimed_at=NOW() WHERE state_hash=? AND provider=? AND expires_at>NOW() AND claimed_at IS NULL",&[json!(auth::token_hash(&state)),json!(provider)]).execute(&app.pool).await?.rows_affected();
    if changed!=1{return Err(AppError::bad("快捷登录状态无效或已使用"));}
    let link=db::one(&app.pool,"SELECT link_user_id,link_token_hash FROM pan_oauth_state WHERE state_hash=?",&[json!(auth::token_hash(&state))]).await?;
    let resp=oauth_request(&cfg,&[("act","callback".into()),("appid",db::scalar(&cfg["appId"])),("appkey",db::scalar(&cfg["appKey"])),("code",code)]).await?;
    let subject=db::scalar(&resp["social_uid"]);
    let avatar=oauth_avatar(&resp).unwrap_or_default();
    if subject.is_empty()||subject.chars().count()>191{return Err(AppError::bad("快捷登录缺少有效身份"));}
    if db::num(&link["linkUserId"])>0{
        let uid=db::num(&link["linkUserId"]);
        let mut tx=app.pool.begin().await?;
        let live=db::query("SELECT u.user_id FROM sys_user u JOIN sys_access_token t ON t.user_id=u.user_id WHERE u.user_id=? AND t.token_hash=? AND t.expires_at>NOW() AND u.status='0' AND u.delete_time IS NULL FOR UPDATE",&[json!(uid),link["linkTokenHash"].clone()]).fetch_optional(&mut *tx).await?;
        if live.is_none(){return Err(AppError::bad("发起绑定的登录会话已失效，请重新登录后绑定"));}
        let current=db::query("SELECT user_id,subject FROM pan_oauth_identity WHERE provider=? AND (subject=? OR user_id=?) FOR UPDATE",&[json!(provider),json!(subject),json!(uid)]).fetch_all(&mut *tx).await?.into_iter().map(db::row).collect::<Result<Vec<_>>>()?;
        if current.iter().any(|r|db::num(&r["userId"])!=uid || db::scalar(&r["subject"])!=subject){return Err(AppError::bad("该第三方身份已绑定其他账号，或当前账号已绑定该渠道"));}
        if current.is_empty(){db::query("INSERT INTO pan_oauth_identity (user_id,provider,subject) VALUES (?,?,?)",&[json!(uid),json!(provider),json!(subject)]).execute(&mut *tx).await?;}
        if !avatar.is_empty(){db::query("UPDATE sys_user SET avatar=? WHERE user_id=? AND COALESCE(avatar,'')=''",&[json!(avatar),json!(uid)]).execute(&mut *tx).await?;}
        db::query("DELETE FROM pan_oauth_state WHERE state_hash=?",&[json!(auth::token_hash(&state))]).execute(&mut *tx).await?;tx.commit().await?;
        let mut response=Redirect::to(&format!("{}/admin/account?oauthLinked={provider}",app.url)).into_response();
        response.headers_mut().insert(header::SET_COOKIE,state_cookie(app,"",0)?);
        response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));
        response.headers_mut().insert(header::REFERRER_POLICY,HeaderValue::from_static("no-referrer"));
        return Ok(response);
    }
    let identity=db::one(&app.pool,"SELECT user_id FROM pan_oauth_identity WHERE provider=? AND subject=?",&[json!(provider),json!(subject)]).await?;
    let uid=if !identity.is_null(){db::num(&identity["userId"])}else{
        login_allowed(&cfg,true,true)?;
        let password=hash_password(app,auth::random_hex(24)).await?;
        let mut tx=app.pool.begin().await?;
        let name=format!("{provider}_{}",auth::random_hex(10));
        let nickname=db::scalar(&resp["nickname"]).chars().take(30).collect::<String>();
        let nickname=if nickname.is_empty(){"网盘用户".into()}else{nickname};
        let uid=db::query("INSERT INTO sys_user (user_name,nick_name,avatar,password,create_by) VALUES (?,?,?,?,'oauth')",&[json!(name),json!(nickname),json!(avatar),json!(password)]).execute(&mut *tx).await?.last_insert_id() as i64;
        db::query("INSERT INTO pan_account_profile (user_id) VALUES (?)",&[json!(uid)]).execute(&mut *tx).await?;
        db::query("INSERT INTO pan_oauth_identity (user_id,provider,subject) VALUES (?,?,?)",&[json!(uid),json!(provider),json!(subject)]).execute(&mut *tx).await?;
        common_role(&mut tx,uid).await?;tx.commit().await?;uid
    };
    if !avatar.is_empty(){db::exec(&app.pool,"UPDATE sys_user SET avatar=? WHERE user_id=? AND COALESCE(avatar,'')=''",&[json!(avatar),json!(uid)]).await?;}
    let exchange=auth::random_hex(32);
    db::exec(&app.pool,"UPDATE pan_oauth_state SET user_id=?,exchange_hash=?,expires_at=DATE_ADD(NOW(),INTERVAL 60 SECOND) WHERE state_hash=?",&[json!(uid),json!(auth::token_hash(&exchange)),json!(auth::token_hash(&state))]).await?;
    let mut response=Redirect::to(&format!("{}/admin/login?oauthCode={exchange}",app.url)).into_response();
    response.headers_mut().insert(header::SET_COOKIE,state_cookie(app,&state,60)?);
    response.headers_mut().insert(header::REFERRER_POLICY,HeaderValue::from_static("no-referrer"));
    response.headers_mut().insert(header::CACHE_CONTROL,HeaderValue::from_static("no-store"));Ok(response)
}

async fn oauth_unlink(app: &App,a: &Actor,i: &Input,provider: &str) -> Result<Response> {
    rate(app,i,"oauth-unlink",&a.id().to_string(),false).await?;
    let cfg=settings(app,"auth",false).await?;
    let mut tx=app.pool.begin().await?;
    db::query("SELECT user_id FROM sys_user WHERE user_id=? FOR UPDATE",&[json!(a.id())]).fetch_one(&mut *tx).await?;
    let identities=db::query("SELECT provider FROM pan_oauth_identity WHERE user_id=? FOR UPDATE",&[json!(a.id())]).fetch_all(&mut *tx).await?.into_iter().map(db::row).collect::<Result<Vec<_>>>()?;
    if !identities.iter().any(|r|r["provider"]==provider){return Err(AppError::missing());}
    let other_enabled=cfg["enabled"]==true && cfg["mode"]!="email_only" && identities.iter().any(|r|r["provider"]!=provider && ((r["provider"]=="qq" && cfg["qqEnabled"]==true)||(r["provider"]=="wx" && cfg["wxEnabled"]==true)));
    if !other_enabled && !a.admin(){
        if cfg["enabled"]!=true || cfg["mode"]=="oauth_only"{return Err(AppError::bad("不能移除当前唯一可用的登录方式"));}
        let verified:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_account_profile WHERE user_id=? AND email_verified=1 AND email IS NOT NULL").bind(a.id()).fetch_one(&mut *tx).await?;
        if verified==0 && !auth::verify(app,i.s("currentPassword"),db::scalar(&a.user["password"])).await?{return Err(AppError::bad("请先绑定验证邮箱，或提供当前密码以确认保留密码登录"));}
    }
    db::query("DELETE FROM pan_oauth_identity WHERE user_id=? AND provider=?",&[json!(a.id()),json!(provider)]).execute(&mut *tx).await?;
    tx.commit().await?;Ok(reply(ok()))
}

async fn mail_tick(app: &App) -> Result<()> {
    let mut tx=app.pool.begin().await?;
    let row=db::query("SELECT mail_id,purpose,payload_cipher,attempts,(CASE WHEN purpose IN('register','reset','change_old','change_new') THEN created_at<=DATE_SUB(NOW(),INTERVAL 15 MINUTE) ELSE created_at<=DATE_SUB(NOW(),INTERVAL 7 DAY) END) AS stale FROM pan_mail_outbox WHERE (status='pending' AND available_at<=NOW()) OR (status='processing' AND lease_until<NOW()) ORDER BY mail_id LIMIT 1 FOR UPDATE",&[]).fetch_optional(&mut *tx).await?.map(db::row).transpose()?.unwrap_or(Value::Null);
    if row.is_null(){tx.commit().await?;return Ok(());}
    let id=db::num(&row["mailId"]);let attempts=db::num(&row["attempts"])+1;
    if attempts>3 || db::num(&row["stale"])==1{
        db::query("UPDATE pan_mail_outbox SET status='failed',payload_cipher='',last_error='邮件过期或超过重试上限' WHERE mail_id=?",&[json!(id)]).execute(&mut *tx).await?;tx.commit().await?;return Ok(());
    }
    db::query("UPDATE pan_mail_outbox SET status='processing',attempts=?,lease_until=DATE_ADD(NOW(),INTERVAL 90 SECOND) WHERE mail_id=?",&[json!(attempts),json!(id)]).execute(&mut *tx).await?;tx.commit().await?;
    let outcome=match unseal(app,"pan.mail",&db::scalar(&row["payloadCipher"])){
        Ok(payload)=>crate::mail::send(app,&db::scalar(&payload["to"]),&db::scalar(&payload["subject"]),&db::scalar(&payload["body"])).await.map(|_|()),
        Err(e)=>Err(e),
    };
    if outcome.is_ok(){
        db::exec(&app.pool,"UPDATE pan_mail_outbox SET status='sent',payload_cipher='',sent_at=NOW(),lease_until=NULL,last_error='' WHERE mail_id=?",&[json!(id)]).await?;
    }else{
        // Never persist SMTP errors containing addresses, tokens or credentials.
        db::exec(&app.pool,"UPDATE pan_mail_outbox SET status=?,payload_cipher=IF(? >= 3,'',payload_cipher),lease_until=NULL,available_at=DATE_ADD(NOW(),INTERVAL ? SECOND),last_error='投递失败；可检查 SMTP 配置' WHERE mail_id=?",&[json!(if attempts>=3{"failed"}else{"pending"}),json!(attempts),json!(30*attempts*attempts),json!(id)]).await?;
    }
    Ok(())
}
pub fn start(app: App) {
    crate::drain::spawn(async move{
        let mut interval=tokio::time::interval(Duration::from_secs(2));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut ticks=0u64;
        while crate::drain::tick(&mut interval).await {ticks+=1;
            if mail_tick(&app).await.is_err(){tracing::warn!("RustPan mail queue tick failed; details redacted");}
            if ticks%300==0{
                for sql in ["DELETE FROM pan_email_challenge WHERE expires_at<DATE_SUB(NOW(),INTERVAL 1 DAY) LIMIT 500","DELETE FROM pan_oauth_state WHERE expires_at<NOW() LIMIT 500","DELETE FROM pan_mail_outbox WHERE status IN ('sent','failed') AND created_at<DATE_SUB(NOW(),INTERVAL 7 DAY) LIMIT 500"]{
                    if db::exec(&app.pool,sql,&[]).await.is_err(){tracing::warn!("RustPan account retention cleanup failed");}
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc,Mutex};

    #[test]
    fn identity_input_rejects_ambiguous_and_header_values() {
        for value in ["a"," a@b ","-admin","admin-","alice/bob","Alice Smith"] {
            assert!(username(value).is_err(),"accepted {value}");
        }
        assert_eq!(username("Alice_01").unwrap(),"alice_01");
        assert!(email("a@example.com\r\nBcc:x@example.com").is_err());
        assert_eq!(email("Alice@Example.COM").unwrap(),"alice@example.com");
    }

    #[test]
    fn reordered_masked_credentials_follow_identity() {
        let old=json!({"providers":[{"code":"a","apiKey":"key-a"},{"code":"b","apiKey":"key-b"}]});
        let mut changed=json!({"providers":[{"code":"b","apiKey":"********"},{"code":"a","apiKey":"********"}]});
        preserve_masked(&mut changed,&old).unwrap();
        assert_eq!(changed["providers"][0]["apiKey"],"key-b");
        assert_eq!(changed["providers"][1]["apiKey"],"key-a");
        redact_integration(&mut changed);
        assert_eq!(changed["providers"][0]["apiKey"],"********");
    }

    #[test]
    fn oauth_avatar_accepts_only_short_https_provider_images() {
        assert_eq!(oauth_avatar(&json!({"faceimg":"https://q1.qlogo.cn/g?b=qq&nk=10000&s=100"})).as_deref(),Some("https://q1.qlogo.cn/g?b=qq&nk=10000&s=100"));
        assert!(oauth_avatar(&json!({"faceimg":"http://example.com/a.png"})).is_none());
        assert!(oauth_avatar(&json!({"faceimg":"https://user:secret@example.com/a.png"})).is_none());
        assert!(oauth_avatar(&json!({"faceimg":format!("https://example.com/{}", "a".repeat(100))})).is_none());
    }

    #[tokio::test]
    async fn encrypted_config_is_bound_to_scope_and_rejects_tampering() {
        let app=App{
            pool:sqlx::mysql::MySqlPoolOptions::new().connect_lazy("mysql://test@127.0.0.1/test").unwrap(),
            key:[7u8;32],url:"http://localhost".into(),captcha:false,token_minutes:30,
            schema:Arc::new(json!({})),gates:Arc::new(Mutex::new(auth::Gates::default())),
            passwords:Arc::new(tokio::sync::Semaphore::new(1)),imports:Arc::new(tokio::sync::Semaphore::new(1)),started:std::time::Instant::now(),
        };
        let cfg=json!({"apiKey":"test-only-key"});
        let encrypted=seal(&app,"pan.setting.integration.ai",&cfg).unwrap();
        assert_eq!(unseal(&app,"pan.setting.integration.ai",&encrypted).unwrap(),cfg);
        assert!(unseal(&app,"pan.setting.integration.storage",&encrypted).is_err());
        assert_ne!(encrypted,seal(&app,"pan.setting.integration.ai",&cfg).unwrap());
        let mut raw=STANDARD.decode(encrypted.strip_prefix("enc:v1:").unwrap()).unwrap();raw[15]^=1;
        assert!(unseal(&app,"pan.setting.integration.ai",&format!("enc:v1:{}",STANDARD.encode(raw))).is_err());
    }
}

/// An authenticated operator tests the saved provider; no arbitrary target or login URL leaks.
pub(crate) async fn test_auth_configuration(app:&App)->Result<Value>{
    let cfg=settings(app,"auth",false).await?;
    let channel=if cfg["qqEnabled"]==true{"qq"}else if cfg["wxEnabled"]==true{"wx"}else{""};
    if cfg["mode"]=="email_only"||channel.is_empty(){return Ok(json!({"ok":false,"skipped":true,"message":"快捷登录未启用；当前本地认证无需连接外部登录接口"}));}
    let start=std::time::Instant::now();
    let value=oauth_request(&cfg,&[("act","login".into()),("appid",db::scalar(&cfg["appId"])),("appkey",db::scalar(&cfg["appKey"])),("type",channel.into()),("redirect_uri",format!("{}/api/pan/auth/oauth/callback",app.url)),("state",auth::random_hex(32))]).await?;
    let url=remote_url(&db::scalar(&value["url"]))?;
    Ok(json!({"ok":true,"channel":channel,"latencyMs":start.elapsed().as_millis(),"redirectOrigin":url.origin().ascii_serialization(),"message":"认证服务已返回有效登录跳转地址"}))
}
