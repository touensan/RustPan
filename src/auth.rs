use crate::{App, AppError, Input, Result, data, db, ok};
use axum::http::{HeaderMap, StatusCode};
use base64::{Engine, engine::general_purpose::STANDARD};
use font8x8::UnicodeFonts;
use rand::{Rng, RngCore};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Gates {
    rates: HashMap<String, (Instant, u32)>,
}
impl Gates {
    pub(crate) fn clear_rate(&mut self, key: &str) {
        self.rates.remove(key);
    }
    pub(crate) fn rate(&mut self, key: String, limit: u32) -> Result<()> {
        let now = Instant::now();
        self.rates
            .retain(|_, (t, _)| now.duration_since(*t) < Duration::from_secs(600));
        if self.rates.len() >= 10000 && !self.rates.contains_key(&key) {
            return Err(AppError(StatusCode::TOO_MANY_REQUESTS, "请求过多".into()));
        }
        let v = self.rates.entry(key).or_insert((now, 0));
        v.1 += 1;
        if v.1 > limit {
            return Err(AppError(
                StatusCode::TOO_MANY_REQUESTS,
                "尝试过多，请 10 分钟后重试".into(),
            ));
        }
        Ok(())
    }
}

// Namespace anonymous challenges separately from passkeys. A wrong answer also
// consumes the challenge, even when two processes receive the same UUID.
fn captcha_id(id: &str) -> String { token_hash(&format!("captcha:{id}")) }
fn captcha_digest(key: &[u8;32], id: &str, answer: &str) -> String {
    let mut sha = Sha256::new();
    sha.update(key);
    sha.update(captcha_id(id));
    sha.update(answer.to_ascii_uppercase());
    hex::encode(sha.finalize())
}
pub(crate) async fn consume(app: &App, id: &str, answer: &str) -> Result<()> {
    let mut tx = app.pool.begin().await?;
    let hash = captcha_id(id);
    let digest: Option<String> = sqlx::query_scalar(
        "SELECT CAST(binding_hash AS CHAR CHARACTER SET utf8mb4) FROM pan_admin_challenge WHERE challenge_hash=? AND purpose='captcha' AND expires_at>NOW() FOR UPDATE"
    ).bind(&hash).fetch_optional(&mut *tx).await?;
    if digest.is_some() {
        sqlx::query("DELETE FROM pan_admin_challenge WHERE challenge_hash=? AND purpose='captcha'")
            .bind(hash).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    if digest.is_some_and(|v| v == captcha_digest(&app.key,id,answer)) { Ok(()) }
    else { Err(AppError::bad("验证码错误或已过期")) }
}
pub fn random_hex(n: usize) -> String {
    let mut b = vec![0; n];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode(b)
}
pub fn token_hash(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}
pub fn bearer(h: &HeaderMap) -> String {
    h.get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or("")
        .into()
}
pub fn validate_password(p: &str) -> Result<()> {
    if p.chars().count() < 12 || p.len() > 72 {
        return Err(AppError::bad("密码至少 12 个字符，最多 72 字节"));
    }
    Ok(())
}
pub async fn hash_password(p: String) -> Result<String> {
    validate_password(&p)?;
    tokio::task::spawn_blocking(move || bcrypt::hash(p, 12))
        .await
        .map_err(|_| AppError::bad("密码处理失败"))?
        .map_err(|_| AppError::bad("密码处理失败"))
}
async fn verify_bcrypt(app: &App, p: String, hash: String) -> Result<bool> {
    let permit = app
        .passwords
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| AppError::bad("服务关闭中"))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        bcrypt::verify(p, &hash).unwrap_or(false)
    })
    .await
    .map_err(|_| AppError::bad("密码处理失败"))
}
pub async fn verify(app: &App, p: String, hash: String) -> Result<bool> {
    if p.len() > 72 {
        return Ok(false);
    }
    verify_bcrypt(app, p, hash).await
}

const ACCESS_CODE_SHA256_PREFIX: &str = "bcrypt-sha256:";

fn prepared_access_code(code: &str) -> (String, bool) {
    if code.len() > 72 {
        (token_hash(code), true)
    } else {
        (code.to_owned(), false)
    }
}

/// Hash an extraction code without inheriting bcrypt's 72-byte truncation.
/// Account passwords deliberately continue to use the stricter legacy format.
pub async fn hash_access_code(app: &App, code: String, cost: u32) -> Result<String> {
    let (prepared, prehashed) = prepared_access_code(&code);
    let permit = app
        .passwords
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| AppError::bad("服务关闭中"))?;
    let hash = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        bcrypt::hash(prepared, cost)
    })
    .await
    .map_err(|_| AppError::bad("提取码处理失败"))?
    .map_err(|_| AppError::bad("提取码处理失败"))?;
    Ok(if prehashed {
        format!("{ACCESS_CODE_SHA256_PREFIX}{hash}")
    } else {
        hash
    })
}

pub async fn verify_access_code(app: &App, code: String, stored: String) -> Result<bool> {
    if code.chars().count() > 256 || code.chars().any(char::is_control) {
        return Ok(false);
    }
    if let Some(hash) = stored.strip_prefix(ACCESS_CODE_SHA256_PREFIX) {
        return verify_bcrypt(app, token_hash(&code), hash.to_owned()).await;
    }
    if code.len() > 72 {
        return Ok(false);
    }
    verify_bcrypt(app, code, stored).await
}

#[derive(Clone)]
pub struct Actor {
    pub user: Value,
    pub roles: Vec<Value>,
    pub role_keys: Vec<String>,
    pub menus: Vec<Value>,
    pub permissions: HashSet<String>,
    /// API credentials never inherit the root bypass or administrative operations.
    pub api_credential: bool,
    pub support_by: Option<i64>,
}
impl Actor {
    pub fn id(&self) -> i64 {
        db::num(&self.user["userId"])
    }
    pub fn admin(&self) -> bool {
        self.id() == 1 && !self.api_credential && self.support_by.is_none()
    }
    pub fn require(&self, p: &str) -> Result<()> {
        if self.admin() || self.permissions.contains(p) {
            Ok(())
        } else {
            Err(AppError::forbidden())
        }
    }
    pub fn superuser(&self) -> Result<()> {
        if self.admin() {
            Ok(())
        } else {
            Err(AppError::forbidden())
        }
    }
}
pub async fn actor(app: &App, h: &HeaderMap) -> Result<Actor> {
    let token = bearer(h);
    if token.is_empty() {
        return Err(AppError(StatusCode::UNAUTHORIZED, "请先登录".into()));
    }
    actor_from_session_hash(app, &token_hash(&token)).await
}
pub async fn actor_from_session_hash(app: &App, session_hash: &str) -> Result<Actor> {
    let mut user=db::one(&app.pool,"SELECT u.*,t.browser AS token_browser FROM sys_user u JOIN sys_access_token t ON t.user_id=u.user_id WHERE t.token_hash=? AND t.expires_at>NOW() AND u.status='0' AND u.delete_time IS NULL",&[json!(session_hash)]).await?;
    let marked_support=user["tokenBrowser"]=="RustPan read-only support";
    if let Some(record)=user.as_object_mut(){record.remove("tokenBrowser");}
    let mut actor=actor_from_record(app,user).await?;
    let support=db::one(&app.pool,"SELECT actor_id,actor_session_hash FROM pan_support_session WHERE token_hash=? AND expires_at>NOW()",&[json!(session_hash)]).await?;
    if marked_support && support.is_null(){return Err(AppError(StatusCode::UNAUTHORIZED,"只读支持会话已结束".into()));}
    if !support.is_null(){
        let administrator=db::num(&support["actorId"]);
        let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sys_access_token t JOIN sys_user u ON u.user_id=t.user_id WHERE t.token_hash=? AND t.user_id=? AND t.expires_at>NOW() AND u.status='0' AND u.delete_time IS NULL").bind(db::scalar(&support["actorSessionHash"])).bind(administrator).fetch_one(&app.pool).await?;
        if administrator!=1||active!=1{return Err(AppError(StatusCode::UNAUTHORIZED,"只读支持会话已结束".into()));}
        app.gates.lock().unwrap().rate(format!("support-read:{session_hash}"),600)?;
        actor.support_by=Some(administrator);actor.roles.clear();actor.role_keys.clear();actor.menus.clear();
        actor.permissions.retain(|p|matches!(p.as_str(),"pan:file:list"|"pan:file:download"));
        crate::pan_operations::audit(app,administrator,"support.access","user",&actor.id().to_string(),"只读支持会话访问",json!({"readOnly":true})).await?;
    }
    Ok(actor)
}
/// Internal workers reload current account and role state before doing user work.
pub async fn actor_for_user(app: &App, user_id: i64) -> Result<Actor> {
    let user=db::one(&app.pool,"SELECT * FROM sys_user WHERE user_id=? AND status='0' AND delete_time IS NULL",&[json!(user_id)]).await?;
    actor_from_record(app,user).await
}
/// Resolve a direct username first, then an immutable legacy alias.  Aliases
/// only select the same sys_user identity and never bypass account status.
pub async fn login_user(app: &App, name: &str) -> Result<Value> {
    let direct=db::one(&app.pool,"SELECT * FROM sys_user WHERE user_name=? AND status='0' AND delete_time IS NULL",&[json!(name)]).await?;
    if !direct.is_null(){return Ok(direct)}
    db::one(&app.pool,"SELECT u.* FROM pan_legacy_login_alias a JOIN sys_user u ON u.user_id=a.user_id WHERE a.alias=? AND u.status='0' AND u.delete_time IS NULL",&[json!(name)]).await
}
async fn actor_from_record(app: &App, user: Value) -> Result<Actor> {
    if user.is_null() {
        return Err(AppError(
            StatusCode::UNAUTHORIZED,
            "登录已过期，请重新登录".into(),
        ));
    }
    let roles=db::rows(&app.pool,"SELECT r.* FROM sys_role r JOIN sys_user_role ur ON r.role_id=ur.role_id WHERE ur.user_id=? AND r.status='0' AND r.delete_time IS NULL",&[user["userId"].clone()]).await?;
    // Inherited roles affect functions, not explicit assignments or data scope.
    let root = db::num(&user["userId"]) == 1;
    let mut effective = roles.clone();
    if root || roles.iter().any(|r| r["roleKey"] == "admin") {
        let common = db::rows(
            &app.pool,
            "SELECT * FROM sys_role WHERE role_key='common' AND status='0' AND delete_time IS NULL",
            &[],
        )
        .await?;
        for role in common {
            if !effective.iter().any(|r| r["roleId"] == role["roleId"]) {
                effective.push(role);
            }
        }
    }
    let mut role_keys: Vec<String> = effective
        .iter()
        .map(|r| db::scalar(&r["roleKey"]))
        .collect();
    if root && !role_keys.iter().any(|key| key == "admin") {
        role_keys.push("admin".into());
    }
    let role_ids: Vec<Value> = effective.iter().map(|r| r["roleId"].clone()).collect();
    let menus = if root {
        db::rows(&app.pool,"SELECT * FROM sys_menu WHERE status='0' AND delete_time IS NULL ORDER BY order_num,menu_id",&[]).await?
    } else if role_ids.is_empty() {
        Vec::new()
    } else {
        db::rows(&app.pool, &format!("SELECT DISTINCT m.* FROM sys_menu m JOIN sys_role_menu rm ON rm.menu_id=m.menu_id WHERE rm.role_id IN ({}) AND m.status='0' AND m.delete_time IS NULL ORDER BY m.order_num,m.menu_id", db::placeholders(role_ids.len())), &role_ids).await?
    };
    let permissions = menus
        .iter()
        .flat_map(|m| {
            db::scalar(&m["perms"])
                .split(',')
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|p| !p.is_empty())
        .collect();
    Ok(Actor {
        user,
        roles,
        role_keys,
        menus,
        permissions,
        api_credential: false,
        support_by: None,
    })
}
pub async fn public_api(app: &App, i: &Input) -> Result<Option<Value>> {
    match (i.method.as_str(), i.path.as_str()) {
        ("GET", "health") => {
            db::one(&app.pool, "SELECT 1 AS alive", &[]).await?;
            Ok(Some(data(
                json!({"status":"ok","version":env!("CARGO_PKG_VERSION"),"testMode":crate::env("RUOYI_TEST_MODE","false")=="true"}),
            )))
        }
        ("GET", "captchaImage") => {
            if !app.captcha {
                return Ok(Some(json!({"code":200,"captchaEnabled":false})));
            }
            app.gates.lock().unwrap().rate(format!("captcha:{}", i.ip), 120)?;
            sqlx::query("DELETE FROM pan_admin_challenge WHERE expires_at<=NOW() AND purpose='captcha' LIMIT 100")
                .execute(&app.pool).await?;
            let active:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pan_admin_challenge WHERE purpose='captcha'")
                .fetch_one(&app.pool).await?;
            if active >= 10000 {
                return Err(AppError(
                    StatusCode::TOO_MANY_REQUESTS,
                    "验证码请求过多".into(),
                ));
            }
            let uuid = random_hex(16);
            let (answer, bytes) = {
                let chars = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
                let mut rng = rand::thread_rng();
                let answer: String = (0..5)
                    .map(|_| chars[rng.gen_range(0..chars.len())] as char)
                    .collect();
                let mut im = image::RgbImage::from_pixel(160, 48, image::Rgb([243, 247, 253]));
                for _ in 0..250 {
                    im.put_pixel(
                        rng.gen_range(0..160),
                        rng.gen_range(0..48),
                        image::Rgb([150, 177, 203]),
                    );
                }
                for (idx, ch) in answer.chars().enumerate() {
                    if let Some(glyph) = font8x8::BASIC_FONTS.get(ch) {
                        let top = rng.gen_range(8..17);
                        for (y, bits) in glyph.iter().enumerate() {
                            for x in 0..8 {
                                if bits & (1 << x) != 0 {
                                    for dy in 0..3 {
                                        for dx in 0..3 {
                                            im.put_pixel(
                                                7 + idx as u32 * 30 + x * 3 + dx,
                                                top + y as u32 * 3 + dy,
                                                image::Rgb([30, 66, 103]),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let mut bytes = Cursor::new(Vec::new());
                im.write_to(&mut bytes, image::ImageFormat::Png)
                    .map_err(|_| AppError::bad("图片生成失败"))?;
                (answer, bytes)
            };
            sqlx::query("INSERT INTO pan_admin_challenge(challenge_hash,user_id,session_hash,purpose,binding_hash,private_state,expires_at) VALUES (?,0,'','captcha',?,'',DATE_ADD(NOW(),INTERVAL 5 MINUTE))")
                .bind(captcha_id(&uuid)).bind(captcha_digest(&app.key,&uuid,&answer)).execute(&app.pool).await?;
            Ok(Some(
                json!({"code":200,"captchaEnabled":true,"uuid":uuid,"img":STANDARD.encode(bytes.into_inner())}),
            ))
        }
        ("POST", "login") => {
            let name = i.s("username");
            if name.is_empty() || name.chars().count() > 64 || i.s("password").len() > 72 {
                return Err(AppError::bad("用户名或密码格式错误"));
            }
            {
                let mut gates = app.gates.lock().unwrap();
                gates.rate(format!("login-ip:{}", i.ip), 100)?;
                gates.rate(format!("login-user:{}", name.to_lowercase()), 10)?;
            }
            if app.captcha { consume(app,&i.s("uuid"),&i.s("code")).await?; }
            let user = login_user(app,&name).await?;
            // A fixed valid bcrypt hash gives unknown users the same expensive verification path.
            let hash = if user.is_null() {
                "$2b$12$LQv3c1yqBWVHxkd0LHAkCOYz6TtxmGsPPoYuFKRH9yJb3OWcxab2u".into()
            } else {
                db::scalar(&user["password"])
            };
            let valid = verify(app, i.s("password"), hash).await? && !user.is_null();
            db::exec(&app.pool,"INSERT INTO sys_logininfor (user_name,ipaddr,status,msg,browser) VALUES (?,?,?,?,?)",&[json!(name),json!(i.ip),json!(if valid{"0"}else{"1"}),json!(if valid{"登录成功"}else{"用户名或密码错误"}),json!(i.headers.get("user-agent").and_then(|v|v.to_str().ok()).unwrap_or("").chars().take(50).collect::<String>())]).await?;
            if !valid {
                return Err(AppError::bad("用户名或密码错误"));
            }
            app.gates
                .lock()
                .unwrap()
                .rates
                .remove(&format!("login-user:{}", name.to_lowercase()));
            let token = random_hex(32);
            let mut tx = app.pool.begin().await?;
            db::query("DELETE FROM sys_access_token WHERE expires_at<=NOW()", &[])
                .execute(&mut *tx)
                .await?;
            db::query("INSERT INTO sys_access_token (user_id,token_hash,ip,browser,expires_at) VALUES (?,?,?,?,DATE_ADD(NOW(),INTERVAL ? MINUTE))",&[user["userId"].clone(),json!(token_hash(&token)),json!(i.ip),json!(i.headers.get("user-agent").and_then(|v|v.to_str().ok()).unwrap_or("").chars().take(255).collect::<String>()),json!(app.token_minutes)]).execute(&mut *tx).await?;
            db::query(
                "UPDATE sys_user SET login_ip=?,login_date=NOW() WHERE user_id=?",
                &[json!(i.ip), user["userId"].clone()],
            )
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Some(json!({"code":200,"msg":"登录成功","token":token})))
        }
        ("POST", "logout") => {
            db::exec(
                &app.pool,
                "DELETE FROM sys_access_token WHERE token_hash=?",
                &[json!(token_hash(&bearer(&i.headers)))],
            )
            .await?;
            Ok(Some(ok()))
        }
        ("POST", "register") => Err(AppError(
            StatusCode::FORBIDDEN,
            "首版由管理员创建用户，未开放公开注册".into(),
        )),
        _ => Ok(None),
    }
}
pub fn tree(rows: &[Value], id: &str, parent: i64, depth: usize) -> Vec<Value> {
    if depth > 32 {
        return Vec::new();
    }
    rows.iter()
        .filter(|r| db::num(&r["parentId"]) == parent)
        .map(|r| {
            let mut r = r.clone();
            let children = tree(rows, id, db::num(&r[id]), depth + 1);
            if !children.is_empty() {
                r["children"] = json!(children);
            }
            r
        })
        .collect()
}
pub fn routers(rows: &[Value], parent: i64, depth: usize) -> Vec<Value> {
    if depth > 32 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for m in rows {
        if db::num(&m["parentId"]) != parent || m["menuType"] == "F" {
            continue;
        }
        let path = db::scalar(&m["path"]);
        let name = db::scalar(&m["routeName"]);
        let component = db::scalar(&m["component"]);
        let section = match db::scalar(&m["remark"]).as_str() {
            "rustpan:navigation:personal" => "personal",
            _ => "management",
        };
        let mut r = json!({"name":if name.is_empty(){db::camel(&format!("_{}",path))}else{name},"path":if parent==0{format!("/{}",path.trim_start_matches('/'))}else{path.clone()},"component":if component.is_empty(){if parent==0{"Layout"}else{"ParentView"}.into()}else{component},"hidden":m["visible"]=="1","meta":{"title":m["menuName"],"icon":m["icon"],"noCache":db::num(&m["isCache"])==1,"navigationSection":section}});
        let children = routers(rows, db::num(&m["menuId"]), depth + 1);
        if !children.is_empty() {
            r["children"] = json!(children);
            r["alwaysShow"] = json!(true);
            r["redirect"] = json!("noRedirect");
        } else if parent == 0 && m["menuType"] == "C" {
            let mut child = r.clone();
            child["path"] = json!(path);
            r["path"] = json!("/");
            r["component"] = json!("Layout");
            r["name"] = json!("");
            r["children"] = json!([child]);
        }
        out.push(r);
    }
    out
}
pub async fn private_api(app: &App, a: &Actor, i: &Input) -> Result<Option<Value>> {
    match (i.method.as_str(), i.path.as_str()) {
        ("GET", "getInfo") => {
            let mut user = db::public(&a.user);
            let email = crate::pan_accounts::email_identity(app, a.id()).await?;
            user["email"] = email["email"].clone();
            user["emailVerified"] = email["emailVerified"].clone();
            user["admin"] = json!(a.admin());
            user["supportReadOnly"] = json!(a.support_by.is_some());
            user["roles"] = json!(a.roles);
            user["dept"] = db::one(
                &app.pool,
                "SELECT * FROM sys_dept WHERE dept_id=?",
                &[user["deptId"].clone()],
            )
            .await?;
            Ok(Some(
                json!({"code":200,"user":user,"roles":a.role_keys,"permissions":if a.admin(){vec!["*:*:*".to_string()]}else{a.permissions.iter().cloned().collect()}}),
            ))
        }
        ("GET", "getRouters") => Ok(Some(data(json!(routers(&a.menus, 0, 0))))),
        ("POST", "unlockscreen") => {
            app.gates
                .lock()
                .unwrap()
                .rate(format!("unlock:{}", a.id()), 10)?;
            if !verify(app, i.s("password"), db::scalar(&a.user["password"])).await? {
                return Err(AppError::bad("密码错误"));
            }
            Ok(Some(ok()))
        }
        _ => Ok(None),
    }
}
pub fn clear_login(app: &App, name: &str) {
    app.gates
        .lock()
        .unwrap()
        .rates
        .remove(&format!("login-user:{}", name.to_lowercase()));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captcha_digest_binds_site_and_challenge() {
        let digest = captcha_digest(&[1;32],"id","Ab234");
        assert_eq!(digest,captcha_digest(&[1;32],"id","AB234"));
        assert_ne!(digest,captcha_digest(&[2;32],"id","AB234"));
        assert_ne!(digest,captcha_digest(&[1;32],"other","AB234"));
        assert_ne!(digest,captcha_digest(&[1;32],"id","wrong"));
    }
    #[test]
    fn password_byte_limit() {
        assert!(validate_password("123456789012").is_ok());
        assert!(validate_password(&"中".repeat(25)).is_err());
    }
    #[test]
    fn extraction_codes_over_bcrypt_limit_use_an_exact_digest() {
        let code = "中".repeat(25);
        let (prepared, prehashed) = prepared_access_code(&code);
        assert!(prehashed);
        assert_eq!(prepared, token_hash(&code));
        assert_eq!(prepared.len(), 64);
        let (plain, prehashed) = prepared_access_code("short-code");
        assert!(!prehashed);
        assert_eq!(plain, "short-code");
    }
    #[test]
    fn rate_limit() {
        let mut g = Gates::default();
        for _ in 0..10 {
            g.rate("key".into(), 10).unwrap();
        }
        assert!(g.rate("key".into(), 10).is_err());
    }
    #[test]
    fn token_is_hashed() {
        let t = random_hex(32);
        assert_eq!(t.len(), 64);
        assert_ne!(token_hash(&t), t);
    }
    #[test]
    fn flattened_routes_keep_scope_paths_and_navigation_sections() {
        let rows = vec![
            json!({"menuId":3101,"parentId":0,"menuType":"C","path":"manage/files","routeName":"","component":"pan/files/index","visible":"0","menuName":"文件管理","icon":"list","isCache":1,"remark":"rustpan:navigation:management"}),
            json!({"menuId":3001,"parentId":0,"menuType":"C","path":"pan/files","routeName":"","component":"pan/files/index","visible":"0","menuName":"我的文件","icon":"documentation","isCache":1,"remark":"rustpan:navigation:personal"}),
            json!({"menuId":3003,"parentId":3001,"menuType":"F","path":"","routeName":"","component":"","visible":"0","menuName":"上传文件","icon":"#","isCache":1,"remark":""}),
        ];
        let routes = routers(&rows, 0, 0);
        assert_eq!(routes[0]["children"][0]["path"], "manage/files");
        assert_eq!(routes[0]["meta"]["navigationSection"], "management");
        assert_eq!(routes[1]["children"][0]["path"], "pan/files");
        assert_eq!(routes[1]["meta"]["navigationSection"], "personal");
        assert!(routes[1]["children"].as_array().unwrap().len() == 1);
    }
}
