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
    let invalid=||AppError::bad("APP_URL 请填写完整站点地址，例如 https://pan.example.com");
    let url=reqwest::Url::parse(&required("APP_URL")?).map_err(|_|invalid())?;
    if !(url.scheme()=="https" || (url.scheme()=="http" && matches!(url.host_str(),Some("localhost"|"127.0.0.1"|"[::1]"))))
        || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some()
        || url.path()!="/" || url.query().is_some() || url.fragment().is_some() {return Err(invalid())}
    Ok(url.origin().ascii_serialization())
}

fn key_file(new_db: bool) -> Result<[u8;32]> {
    let dir=state();
    let fail=||AppError::bad("无法读取匹配的站点密钥，请检查 DATA_DIR 权限并从同站备份恢复 site.key");
    fs::create_dir_all(&dir).map_err(|_| fail())?;
    let name=dir.join("site.key");
    if new_db && !name.exists() {
        let temp=dir.join(format!(".key-{}",auth::random_hex(16)));
        let mut file=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp).map_err(|_|fail())?;
        let result=file.write_all(auth::random_hex(32).as_bytes()).and_then(|_|file.sync_all()).and_then(|_|fs::hard_link(&temp,&name));
        let _=fs::remove_file(temp);
        result.map_err(|_|fail())?;
    }
    let text=fs::read_to_string(name).map_err(|_|fail())?;
    hex::decode(text.trim()).map_err(|_|fail())?.try_into().map_err(|_|fail())
}

// Require both an empty schema and a fresh data directory. Never adopt another
// site's database, recreate a missing key, or reset the password on restart.
pub async fn prepare(pool:&MySqlPool,socket:Option<&std::net::TcpListener>) -> Result<[u8;32]> {
    let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()").fetch_one(pool).await?;
    if count==0 {
        let socket=socket.ok_or_else(||AppError::bad("请先启动站点完成安装"))?;
        let password=required("ADMIN_INITIAL_PASSWORD")?;
        auth::validate_password(&password)?;
        if password==required("RUSTPAN_DB_PASSWORD")? {return Err(AppError::bad("管理员密码与数据库密码必须不同"));}
        if state().join("site.key").exists() || state().join("pan").exists() {
            return Err(AppError::bad("数据目录已有站点，但数据库为空。请核对库名或恢复同站备份"));
        }
        let key=key_file(true)?;
        initialize(pool,password,key,socket).await?;
        println!("RustPan 初始化完成，请登录 admin 后移除 ADMIN_INITIAL_PASSWORD。");
        return Ok(key)
    }
    let exists:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE() AND table_name='rustpan_installation'").fetch_one(pool).await?;
    if exists!=1 {return Err(AppError::bad("数据库非空且不是已安装的 RustPan，请选择独立空库。未覆盖现有数据"));}
    let key=key_file(false)?;
    let saved:Option<String>=sqlx::query_scalar("SELECT key_id FROM rustpan_installation WHERE id=1").fetch_optional(pool).await?;
    if saved!=Some(hex::encode(Sha256::digest(key))) {return Err(AppError::bad("数据库与站点密钥不匹配，或初始化未完成。请恢复配套的数据库与 site.key"));}
    sqlx::migrate!().run(pool).await.map_err(|e|{tracing::error!("migration failed: {e}");AppError::bad("数据库迁移失败，请检查备份和运行日志")})?;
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
async fn initialize(pool:&MySqlPool,password:String,key:[u8;32],socket:&std::net::TcpListener)->Result<()> {
    use axum::{Router, routing::get, response::Html, http::{StatusCode,header}};
    let listener=socket.try_clone().and_then(tokio::net::TcpListener::from_std)
        .map_err(|_|AppError::bad("无法打开安装进度页"))?;
    let installing=Router::new()
        .route("/health/live",get(||async{(StatusCode::ACCEPTED,"initializing")}))
        .fallback(||async{(StatusCode::SERVICE_UNAVAILABLE,[(header::RETRY_AFTER,"3")],Html(include_str!("install.html")))})
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(header::CONNECTION,header::HeaderValue::from_static("close")))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(header::CACHE_CONTROL,header::HeaderValue::from_static("no-store")));
    tokio::select!{
        result=db::initialize(pool,password,Some(hex::encode(Sha256::digest(key))))=>result,
        _=axum::serve(listener,installing)=>Err(AppError::bad("安装进度服务退出")),
    }
}
