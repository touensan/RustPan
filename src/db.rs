//! SQL identifiers come only from the bundled schema; all values use bind parameters.
use crate::{AppError, Result};
use serde_json::{Value, json};
use sqlx::{Column, MySql, MySqlPool, Row, TypeInfo, ValueRef, mysql::MySqlRow};

pub fn scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        _ => v.to_string(),
    }
}
pub fn num(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| scalar(v).parse().unwrap_or(0))
}
pub fn snake(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}
pub fn camel(s: &str) -> String {
    let mut upper = false;
    let mut out = String::new();
    for c in s.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}
pub fn public(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("password");
        o.remove("tokenHash");
        o.remove("deleteTime");
    }
    v
}
pub fn row(r: MySqlRow) -> Result<Value> {
    let mut out = serde_json::Map::new();
    for c in r.columns() {
        let n = c.name();
        let raw = r.try_get_raw(n)?;
        let v = if raw.is_null() {
            Value::Null
        } else {
            match c.type_info().name() {
                "BIGINT" | "INT" | "SMALLINT" | "TINYINT" | "MEDIUMINT" => {
                    json!(r.try_get::<i64, _>(n)?)
                }
                "BIGINT UNSIGNED" | "INT UNSIGNED" | "SMALLINT UNSIGNED" | "TINYINT UNSIGNED" => {
                    json!(r.try_get::<u64, _>(n)?)
                }
                "DATETIME" | "TIMESTAMP" => json!(
                    r.try_get::<chrono::NaiveDateTime, _>(n)?
                        .format("%Y-%m-%d %H:%M:%S")
                        .to_string()
                ),
                "FLOAT" | "DOUBLE" => json!(r.try_get::<f64, _>(n)?),
                "BINARY" | "VARBINARY" => json!(
                    String::from_utf8(r.try_get::<Vec<u8>, _>(n)?)
                        .map_err(|_| AppError::bad("数据库二进制文本不是有效 UTF-8"))?
                ),
                _ => json!(r.try_get::<String, _>(n)?),
            }
        };
        out.insert(camel(n), v);
    }
    Ok(Value::Object(out))
}
pub fn query<'a>(
    sql: &'a str,
    args: &[Value],
) -> sqlx::query::Query<'a, MySql, sqlx::mysql::MySqlArguments> {
    let mut q = sqlx::query(sql);
    for a in args {
        q = match a {
            Value::Null => q.bind(None::<String>),
            Value::Bool(b) => q.bind(*b as i64),
            Value::Number(n) => q.bind(n.as_i64().unwrap_or(0)),
            _ => q.bind(scalar(a)),
        };
    }
    q
}
pub async fn rows(pool: &MySqlPool, sql: &str, args: &[Value]) -> Result<Vec<Value>> {
    query(sql, args)
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(row)
        .collect()
}
pub async fn one(pool: &MySqlPool, sql: &str, args: &[Value]) -> Result<Value> {
    Ok(rows(pool, sql, args)
        .await?
        .into_iter()
        .next()
        .unwrap_or(Value::Null))
}
pub async fn exec(pool: &MySqlPool, sql: &str, args: &[Value]) -> Result<u64> {
    Ok(query(sql, args).execute(pool).await?.last_insert_id())
}
pub fn placeholders(n: usize) -> String {
    vec!["?"; n].join(",")
}
pub fn identifiers(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !s.as_bytes()[0].is_ascii_digit()
}
pub fn ids(s: &str) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for x in s.split(',') {
        let n = x.parse::<i64>().map_err(|_| AppError::bad("ID 格式错误"))?;
        if n <= 0 {
            return Err(AppError::bad("ID 格式错误"));
        }
        let v = json!(n);
        if !out.contains(&v) {
            out.push(v);
        }
    }
    if out.len() > 100 {
        return Err(AppError::bad("每次最多 100 条"));
    }
    Ok(out)
}

pub enum InitialAdmin {
    Password(String),
    RustSiteHash(String),
}

// A later additive release can already have run. SQLx still verifies the
// checksum of every known migration, and refuses dirty migrations.
pub fn migrator() -> sqlx::migrate::Migrator {
    let mut migrations = sqlx::migrate!();
    migrations.set_ignore_missing(true);
    migrations
}

pub async fn initialize(pool: &MySqlPool, admin: InitialAdmin, key_id: Option<String>) -> Result<()> {
    if let InitialAdmin::Password(password) = &admin {
        crate::auth::validate_password(password)?;
    }
    let mut guard=pool.acquire().await?;
    guard.close_on_drop();
    let lock = sqlx::query_scalar::<_, i64>("SELECT GET_LOCK(SHA2(CONCAT('rustpan:', DATABASE()),256),10)")
        .fetch_one(&mut *guard)
        .await?;
    if lock != 1 {
        return Err(AppError::bad("初始化正在运行"));
    }
    // Migrations are tracked by SQLx, and seed data is committed as one transaction.
    migrator().run(pool).await.map_err(|e| {
        tracing::error!("migration failed: {e}");
        AppError::bad("数据库迁移失败，请检查服务端日志")
    })?;
    let mut tx = pool.begin().await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sys_user")
        .fetch_one(&mut *tx)
        .await?;
    if count > 0 {
        return Err(AppError::bad("数据库已初始化，拒绝覆盖用户"));
    }
    // Migrations run before rows are seeded. Keep common's personal-only grants
    // in seed.json as well as migration 0003, or fresh init would restore the
    // upstream administrative example grants after the migration removed them.
    let mut seed: Value =
        serde_json::from_str(include_str!("../database/seed.json")).expect("bundled seed");
    let hash = match admin {
        InitialAdmin::Password(password) => crate::auth::hash_password(password).await?,
        InitialAdmin::RustSiteHash(hash) => {
            // Only consume the staged hash if the administrator and site marker commit too.
            let removed = sqlx::query("DELETE FROM rustpan_bootstrap WHERE key_id=? AND password_hash=?")
                .bind(&key_id).bind(&hash).execute(&mut *tx).await?;
            if removed.rows_affected() != 1 {
                return Err(AppError::bad("安装信息已变更，已停止创建管理员"));
            }
            hash
        }
    };
    seed["sys_user"][0]["password"] = json!(hash);
    for (table, rows) in seed.as_object().unwrap() {
        for r in rows.as_array().unwrap() {
            let o = r.as_object().unwrap();
            let cols: Vec<_> = o.keys().map(|k| format!("`{k}`")).collect();
            let vals: Vec<_> = o.values().cloned().collect();
            query(
                &format!(
                    "INSERT INTO `{table}` ({}) VALUES ({})",
                    cols.join(","),
                    placeholders(vals.len())
                ),
                &vals,
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    // New databases had no roles when migration 0006 ran. The definitions and
    // grants are idempotent, so apply them after the common/admin roles exist.
    sqlx::raw_sql(include_str!("../migrations/0006_pan_navigation.sql"))
        .execute(&mut *tx)
        .await?;
    sqlx::raw_sql(include_str!("../migrations/0008_pan_account_navigation.sql"))
        .execute(&mut *tx)
        .await?;
    sqlx::raw_sql(include_str!("../migrations/0012_pan_moderation_navigation.sql"))
        .execute(&mut *tx)
        .await?;
    sqlx::raw_sql(include_str!("../migrations/0016_pan_storage_navigation.sql"))
        .execute(&mut *tx)
        .await?;
    // These business migrations end with idempotent navigation statements.
    // Replay that audited suffix only, never CREATE TABLE or business seed data.
    for migration in [
        include_str!("../migrations/0018_pan_shares_zip.sql"),
        include_str!("../migrations/0019_pan_billing.sql"),
        include_str!("../migrations/0020_pan_automation_metrics.sql"),
        include_str!("../migrations/0022_pan_paid.sql"),
        include_str!("../migrations/0023_pan_operations.sql"),
    ] {
        let start=migration.find("INSERT IGNORE INTO sys_menu").expect("business migration navigation suffix");
        sqlx::raw_sql(&migration[start..]).execute(&mut *tx).await?;
    }
    // These updates also affect the upstream starter menus inserted by seed.json.
    for sql in [include_str!("../migrations/0028_pan_navigation_sections.sql"),
                include_str!("../migrations/0034_pan_admin_information_architecture.sql")] {
        sqlx::raw_sql(sql).execute(&mut *tx).await?;
    }
    if let Some(id) = key_id {
        sqlx::query("INSERT INTO rustpan_installation (id,key_id) VALUES(1,?)")
            .bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
