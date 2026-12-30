use super::*;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Defaults {
    pub visibility: Option<String>,
    pub hash: Option<String>,
}

impl Defaults {
    pub fn summary(&self) -> Value {
        json!({"visibility":self.visibility, "passwordRequired":self.hash.is_some()})
    }
}

pub(super) async fn read(app: &App, uid: i64) -> Result<Defaults> {
    let key = format!("upload.defaults.{uid}");
    let cipher: Option<String> = sqlx::query_scalar("SELECT value_cipher FROM pan_account_setting WHERE setting_name=?")
        .bind(&key).fetch_optional(&app.pool).await?;
    let Some(cipher) = cipher else { return Ok(Defaults::default()); };
    serde_json::from_value(crate::pan_accounts::unseal(app, &key, &cipher)?)
        .map_err(|_| AppError::bad("上传默认设置读取失败"))
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
pub(super) struct Change {
    visibility: Option<String>,
    code_action: String,
    extraction_code: Option<String>,
    file_ids: Option<Vec<String>>,
}

impl Change {
    async fn password(&self, app: &App) -> Result<Option<Option<String>>> {
        if let Some(v) = &self.visibility {
            if !matches!(v.as_str(), "public" | "private" | "hidden") {
                return Err(AppError::bad("请选择有效的可见性"));
            }
        }
        match (self.code_action.as_str(), &self.extraction_code) {
            ("keep", None) => Ok(None),
            ("clear", None) => Ok(Some(None)),
            ("set", Some(code)) if (4..=32).contains(&code.chars().count()) && !code.chars().any(char::is_control) && !code.trim().is_empty() =>
                Ok(Some(Some(auth::hash_access_code(app, code.clone(), 12).await?))),
            _ => Err(AppError::bad("请检查提取码设置，提取码需 4 至 32 个字符")),
        }
    }
}

async fn owner(app: &App, headers: &HeaderMap, permission: &str) -> Result<auth::Actor> {
    let actor = auth::actor(app, headers).await?;
    crate::pan_accounts::require_bound_email(app, &actor).await?;
    actor.require("pan:file:list")?;
    actor.require(permission)?;
    Ok(actor)
}

pub(super) async fn save(State(app): State<App>, headers: HeaderMap, Json(change): Json<Change>) -> Result<Json<Value>> {
    let actor = owner(&app, &headers, "pan:file:upload").await?;
    let uid = actor.id();
    let effective = crate::pan_billing::effective(&app, uid).await?;
    if change.file_ids.is_some() || change.visibility.is_none() { return Err(AppError::bad("请选择上传可见性")); }
    if (!effective.paid || effective.storage_pool=="free_local") && change.visibility.as_deref()!=Some("public") {
        return Err(AppError::bad("当前存储仅支持公开展示"));
    }
    let password = change.password(&app).await?;
    let key = format!("upload.defaults.{uid}");
    let mut tx = app.pool.begin().await?;
    let cipher: Option<String> = sqlx::query_scalar("SELECT value_cipher FROM pan_account_setting WHERE setting_name=? FOR UPDATE")
        .bind(&key).fetch_optional(&mut *tx).await?;
    let hash = match (password, cipher) {
        (Some(hash), _) => hash,
        (None, Some(cipher)) => crate::pan_accounts::unseal(&app, &key, &cipher)?["hash"].as_str().map(str::to_owned),
        _ => None,
    };
    let defaults = Defaults { visibility: change.visibility, hash };
    let sealed = crate::pan_accounts::seal(&app, &key, &json!(defaults))?;
    sqlx::query("INSERT INTO pan_account_setting(setting_name,value_cipher,updated_by) VALUES(?,?,?) ON DUPLICATE KEY UPDATE value_cipher=VALUES(value_cipher),updated_by=VALUES(updated_by)")
        .bind(&key).bind(sealed).bind(uid).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(data(defaults.summary())))
}

pub(super) async fn batch(State(app): State<App>, headers: HeaderMap, Json(mut change): Json<Change>) -> Result<Json<Value>> {
    let actor = owner(&app, &headers, "pan:file:edit").await?;
    let mut ids = change.file_ids.take().unwrap_or_default();
    if ids.is_empty() || ids.len()>200 { return Err(AppError::bad("请选择 1 至 200 个文件")); }
    ids.sort_unstable();
    ids.dedup();
    let password = change.password(&app).await?;
    if password.is_none() && change.visibility.is_none() { return Err(AppError::bad("请选择要修改的设置")); }
    let mut tx = app.pool.begin().await?;
    for id in &ids {
        valid_id(id)?;
        let (principal, pool): (String,String) = sqlx::query_as(
            "SELECT f.principal,o.storage_pool FROM pan_files f JOIN pan_objects o ON o.object_id=f.object_id WHERE f.file_id=? AND f.user_id=? AND f.deleted_at IS NULL FOR UPDATE")
            .bind(id).bind(actor.id()).fetch_optional(&mut *tx).await?.ok_or_else(AppError::missing)?;
        if let Some(v) = &change.visibility {
            if pool=="free_local" && v!="public" { return Err(AppError::bad("所选文件包含必须公开展示的免费存储文件，本次未修改")); }
            sqlx::query("UPDATE pan_files SET visibility=?,updated_at=NOW() WHERE file_id=?")
                .bind(v).bind(id).execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO pan_file_access(file_id,access_version) VALUES(?,2) ON DUPLICATE KEY UPDATE access_version=access_version+1")
            .bind(id).execute(&mut *tx).await?;
        if let Some(hash) = &password {
            sqlx::query("UPDATE pan_file_access SET password_hash=? WHERE file_id=?").bind(hash).bind(id).execute(&mut *tx).await?;
        }
        sqlx::query("DELETE FROM pan_file_grant WHERE file_id=?").bind(id).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO pan_file_events(actor_user_id,principal,file_id,action,detail) VALUES (?,?,?,'file.link','batch access policy changed')")
            .bind(actor.id()).bind(principal).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(data(json!({"count":ids.len()}))))
}
