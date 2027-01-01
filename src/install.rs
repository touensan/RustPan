//! RustSite starts a read-only release with a dedicated, persistent DATA_DIR.
use crate::{auth, db, env, AppError, Result};
use sha2::{Digest, Sha256};
use sqlx::{MySqlPool, mysql::MySqlConnectOptions};
use std::{path::PathBuf, fs, io::Write, os::unix::fs::{OpenOptionsExt,PermissionsExt}};

pub fn state() -> PathBuf {
    PathBuf::from(env("DATA_DIR","runtime"))
}
pub fn avatars() -> PathBuf {
    state().join("uploads")
}
fn required(name: &str) -> Result<String> {
    let v=env(name,"");
    if v.trim().is_empty() { return Err(AppError::bad(&format!("请在运行参数中填写 {name}"))); }
    Ok(v)
}

pub fn database() -> Result<MySqlConnectOptions> {
    let user=required("RUSTPAN_DB_USER")?;
    let database=required("RUSTPAN_DB_NAME")?;
    if user.eq_ignore_ascii_case("root") || ["mysql","information_schema","performance_schema","sys"].contains(&database.to_ascii_lowercase().as_str()) {
        return Err(AppError::bad("请使用本网站独立的空库和专用数据库用户"));
    }
    let port=env("RUSTPAN_DB_PORT","3306").parse().map_err(|_|AppError::bad("数据库端口无效"))?;
    Ok(MySqlConnectOptions::new().host("127.0.0.1").port(port)
       .username(&user).password(&required("RUSTPAN_DB_PASSWORD")?).database(&database))
}

pub fn origin() -> Result<String> {
    parse_origin(&required("APP_URL")?)
}

fn parse_origin(raw: &str) -> Result<String> {
    let invalid=||AppError::bad("APP_URL 请填写完整 HTTP 或 HTTPS 站点地址");
    let url=reqwest::Url::parse(raw).map_err(|_|invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some()
        || url.path()!="/" || url.query().is_some() || url.fragment().is_some() {return Err(invalid())}
    Ok(url.origin().ascii_serialization())
}

#[test]
fn managed_site_origins() {
    for address in ["http://pan.example.com", "https://pan.example.com", "http://localhost:8000"] {
        assert_eq!(parse_origin(address).ok().as_deref(), Some(address));
    }
    for bad in ["ftp://pan.example.com", "http://user@pan.example.com", "http://pan.example.com/path",
                "http://pan.example.com/?q=1", "http://pan.example.com/#fragment"] {
        assert!(parse_origin(bad).is_err());
    }
}

fn key_file(new_db: bool) -> Result<[u8;32]> {
    let dir=state();
    let fail=||AppError::bad("无法读取匹配的站点密钥，请检查 DATA_DIR 权限并从同站备份恢复 site.key");
    fs::create_dir_all(&dir).map_err(|_| fail())?;
    let name=dir.join("site.key");
    if new_db {
        let temp=dir.join(format!(".key-{}",auth::random_hex(16)));
        let mut file=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp).map_err(|_|fail())?;
        let result=file.write_all(auth::random_hex(32).as_bytes()).and_then(|_|file.sync_all()).and_then(|_|fs::hard_link(&temp,&name));
        let _=fs::remove_file(temp);
        result.map_err(|_|fail())?;
    }
    let text=fs::read_to_string(name).map_err(|_|fail())?;
    hex::decode(text.trim()).map_err(|_|fail())?.try_into().map_err(|_|fail())
}

// RustSite 3 discards firstBoot fields and restarts the process as soon as its
// first probe succeeds. Commit only a bound bcrypt hash before that probe.
// DDL and seeding must wait for the second process, which has no password.
const SETUP_PASSWORD: &str = "RUSTPAN_SETUP_PASSWORD";

pub async fn prepare(pool: &MySqlPool, socket: Option<&std::net::TcpListener>) -> Result<[u8; 32]> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()"
    ).fetch_one(pool).await?;
    let quick = std::env::var_os(SETUP_PASSWORD).is_some();
    let serving = || socket.ok_or_else(|| AppError::bad("请先启动站点完成安装"));
    if count == 0 {
        let socket = serving()?;
        let password = required(if quick { SETUP_PASSWORD } else { "ADMIN_INITIAL_PASSWORD" })?;
        auth::validate_password(&password)?;
        if password == required("RUSTPAN_DB_PASSWORD")? {
            return Err(AppError::bad("管理员密码与数据库密码必须不同"));
        }
        if state().join("site.key").exists() || state().join("pan").exists() {
            return Err(AppError::bad("数据目录已有站点，但数据库为空。请核对库名或恢复同站备份"));
        }
        let key = key_file(true)?;
        let key_id = hex::encode(Sha256::digest(key));
        if quick {
            let hash = auth::hash_password(password).await?;
            sqlx::query("CREATE TABLE rustpan_bootstrap (
                key_id CHAR(64) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
                password_hash VARBINARY(60) NOT NULL
            ) ENGINE=InnoDB").execute(pool).await?;
            sqlx::query("INSERT INTO rustpan_bootstrap (key_id,password_hash) VALUES (?,?)")
                .bind(key_id).bind(hash).execute(pool).await?;
            println!("已准备好管理员账号，等待 Rust 站点管理器移除初始密码并重启。");
            return progress(socket, std::future::pending()).await;
        }
        let admin = db::InitialAdmin::Password(password);
        progress(socket, db::initialize(pool, admin, Some(key_id))).await?;
        println!("RustPan 初始化完成，请登录 admin 后移除 ADMIN_INITIAL_PASSWORD。");
        return Ok(key);
    }

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT CAST(table_name AS CHAR CHARACTER SET utf8mb4) FROM information_schema.tables WHERE table_schema=DATABASE()
         AND table_name IN ('rustpan_installation','rustpan_bootstrap')"
    ).fetch_all(pool).await?;
    if quick || tables.is_empty() {
        return Err(AppError::bad("数据库非空，快捷安装需要独立空库。未覆盖现有数据"));
    }
    let key = key_file(false)?;
    let key_id = hex::encode(Sha256::digest(key));
    let mismatch = || AppError::bad("数据库与站点密钥不匹配，或初始化未完成。请恢复配套的数据库与 site.key");
    if tables.iter().any(|name| name == "rustpan_installation") {
        let saved: Option<String> = sqlx::query_scalar("SELECT key_id FROM rustpan_installation WHERE id=1")
            .fetch_optional(pool).await?;
        if let Some(saved) = saved {
            if saved != key_id { return Err(mismatch()); }
            db::migrator().run(pool).await.map_err(|e| {
                tracing::error!("migration failed: {e}");
                AppError::bad("数据库迁移失败，请检查备份和运行日志")
            })?;
            return Ok(key);
        }
    }
    // A restart while migrating may already have created rustpan_installation.
    // Only the matching pending database and site.key can resume initialization.
    if !tables.iter().any(|name| name == "rustpan_bootstrap") {
        return Err(mismatch());
    }
    let bytes: Vec<u8> = sqlx::query_scalar("SELECT password_hash FROM rustpan_bootstrap WHERE key_id=?")
        .bind(&key_id).fetch_optional(pool).await?.ok_or_else(mismatch)?;
    let hash = String::from_utf8(bytes).map_err(|_| mismatch())?;
    let admin = db::InitialAdmin::RustSiteHash(hash);
    progress(serving()?, db::initialize(pool, admin, Some(key_id))).await?;
    println!("RustPan 快捷安装完成，请使用 admin 登录。");
    Ok(key)
}

const ENGINE:&str="d88d69f26a5673144c12ef111da85a29072d1070c0d2fb5aeed421809ac10ef4";
const MODEL:&str="60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe";
fn checksum(path:&std::path::Path)->Result<String>{
    let mut sha=Sha256::new();
    let mut input=fs::File::open(path).map_err(|_|AppError::bad("无法读取语音组件"))?;
    std::io::copy(&mut input,&mut sha).map_err(|_|AppError::bad("语音组件校验失败"))?;
    Ok(hex::encode(sha.finalize()))
}
pub static ASR:std::sync::OnceLock<(String,String)>=std::sync::OnceLock::new();
pub fn audio() -> Result<()> {
    let base=PathBuf::from("asr");
    if !base.is_dir() {return Ok(());}
    let model=base.join("ggml-base.bin");
    let program=base.join("whisper-cli");
    if checksum(&program)?!=ENGINE || checksum(&model)?!=MODEL {
        return Err(AppError::bad("语音程序或模型校验失败，请重新下载完整的 ZIP"));
    }
    // RustSite makes all files except the main executable read-only and non-executable.
    let folder=state().join("bin");
    let fail=||AppError::bad("无法在 DATA_DIR 初始化语音组件");
    fs::create_dir_all(&folder).map_err(|_|fail())?;
    let target=folder.join(format!("whisper-{ENGINE}"));
    if !target.is_file() || checksum(&target)?!=ENGINE {
        let tmp=folder.join(auth::random_hex(16));
        fs::copy(&program,&tmp).map_err(|_|fail())?;
        if checksum(&tmp)?!=ENGINE {let _=fs::remove_file(tmp);return Err(fail());}
        fs::rename(tmp,&target).map_err(|_|fail())?;
    }
    fs::set_permissions(&target,fs::Permissions::from_mode(0o700)).map_err(|_|fail())?;
    let absolute=|p:PathBuf|p.canonicalize().map(|p|p.to_string_lossy().into_owned()).map_err(|_|fail());
    ASR.set((absolute(target)?,absolute(model)?)).map_err(|_|fail())
}

// The panel allows 10 seconds for a process to answer. Only expose a read-only
// progress page during first installation. Keep /api/health unavailable until
// the database migrations, credentials and application routes are ready.
async fn progress<T>(
    socket: &std::net::TcpListener,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    use axum::{Router, routing::get, response::Html, http::{StatusCode,header}};
    let listener=socket.try_clone().and_then(tokio::net::TcpListener::from_std)
        .map_err(|_|AppError::bad("无法打开安装进度页"))?;
    let installing=Router::new()
        .route("/health/ready",get(||async{(StatusCode::SERVICE_UNAVAILABLE,"initializing")}))
        .route("/health/live",get(||async{(StatusCode::ACCEPTED,"initializing")}))
        .fallback(||async{(StatusCode::SERVICE_UNAVAILABLE,[(header::RETRY_AFTER,"3")],Html(include_str!("install.html")))})
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(header::CONNECTION,header::HeaderValue::from_static("close")))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(header::CACHE_CONTROL,header::HeaderValue::from_static("no-store")));
    tokio::select!{
        result=work=>result,
        _=axum::serve(listener,installing)=>Err(AppError::bad("安装进度服务退出")),
    }
}
