//! Legacy adapters are read-only. DB locators contain an allowlisted root key and
//! relative components; application callers never pass an arbitrary filesystem path.
use crate::{AppError, Result};
use axum::http::StatusCode;
use md5::Md5;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, ffi::CString, fs::File, os::{fd::{AsRawFd, FromRawFd}, unix::ffi::OsStrExt}, path::Path, sync::{Arc, OnceLock}, time::Duration};

fn denied() -> AppError { AppError(StatusCode::SERVICE_UNAVAILABLE, "旧来源只读访问不可用".into()) }
pub(super) fn valid_relative(value: &str) -> bool {
    !value.is_empty() && value.len() <= 1024 && !value.contains(['\0', '\\'])
        && value.split('/').all(|v| !v.is_empty() && v != "." && v != "..")
}
fn root_map() -> Result<BTreeMap<String, String>> {
    let raw = std::env::var("RUSTPAN_LEGACY_LOCAL_ROOTS").unwrap_or_else(|_| "{}".into());
    if raw.len() > 8192 { return Err(denied()); }
    let roots: BTreeMap<String, String> = serde_json::from_str(&raw).map_err(|_| denied())?;
    if roots.len() > 8 || roots.iter().any(|(key, path)| {
        key.is_empty() || key.len() > 32 || !key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            || !path.starts_with('/') || path == "/" || path.contains('\0')
            || path.split('/').skip(1).any(|v| v.is_empty() || v == "." || v == "..")
    }) { return Err(denied()); }
    Ok(roots)
}
pub(super) fn configured() -> Result<()> { if root_map()?.is_empty() { Err(denied()) } else { Ok(()) } }

// Each component is opened relative to its already-open parent. O_NOFOLLOW rejects
// symlinks and prevents rename/symlink races from escaping the configured root.
// Every returned fd has exactly one File owner; CString lives through each syscall.
fn open_beneath(root: &str, relative: &str) -> Result<File> {
    if !valid_relative(relative) || !root.starts_with('/') { return Err(denied()); }
    let mut directory = File::open("/").map_err(|_| denied())?;
    let parts: Vec<_> = Path::new(root).components().skip(1).map(|v| v.as_os_str())
        .chain(Path::new(relative).components().map(|v| v.as_os_str())).collect();
    for (index, component) in parts.iter().enumerate() {
        let name = CString::new(component.as_bytes()).map_err(|_| denied())?;
        let flags = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW
            | if index + 1 == parts.len() { libc::O_NONBLOCK } else { libc::O_DIRECTORY };
        let fd = unsafe { libc::openat(directory.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 { return Err(denied()); }
        directory = unsafe { File::from_raw_fd(fd) };
    }
    if !directory.metadata().map_err(|_| denied())?.is_file() { return Err(denied()); }
    Ok(directory)
}
pub(super) async fn open(key: &str) -> Result<tokio::fs::File> {
    if !valid_relative(key) { return Err(denied()); }
    let (root_key, relative) = key.split_once('/').ok_or_else(denied)?;
    let root = root_map()?.remove(root_key).ok_or_else(denied)?;
    let relative = relative.to_owned();
    static OPEN_LIMIT: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    let permit = OPEN_LIMIT.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(2)))
        .clone().try_acquire_owned().map_err(|_| denied())?;
    let work = tokio::task::spawn_blocking(move || { let _permit = permit; open_beneath(&root, &relative) });
    // A timed-out kernel operation retains its permit until the blocking task exits,
    // so repeated unavailable mounts cannot allocate unlimited blocking threads.
    let file = tokio::time::timeout(Duration::from_secs(5), work).await.map_err(|_| denied())?
        .map_err(|_| denied())??;
    Ok(tokio::fs::File::from_std(file))
}

pub(super) struct Integrity { sha: Sha256, md5: Md5, total: i64, expected: i64 }
impl Integrity {
    pub(super) fn new(expected: i64) -> Result<Self> {
        if expected < 1 { return Err(denied()); }
        Ok(Self { sha: Sha256::new(), md5: Md5::new(), total: 0, expected })
    }
    pub(super) fn update(&mut self, bytes: &[u8]) -> Result<()> {
        self.total = self.total.checked_add(bytes.len() as i64).ok_or_else(denied)?;
        if self.total > self.expected { return Err(denied()); }
        self.sha.update(bytes); self.md5.update(bytes); Ok(())
    }
    pub(super) fn finish(self, sha: Option<&str>, md5: Option<&str>) -> Result<String> {
        let actual_sha = hex::encode(self.sha.finalize());
        let actual_md5 = hex::encode(self.md5.finalize());
        if self.total != self.expected || sha.is_none() && md5.is_none()
            || sha.is_some_and(|v| v != actual_sha) || md5.is_some_and(|v| v != actual_md5) {
            return Err(AppError(StatusCode::BAD_GATEWAY, "存储对象独立摘要校验失败".into()));
        }
        Ok(actual_sha)
    }
    /// Used exclusively for R2 multipart objects whose per-part SHA256s were verified
    /// at upload time and whose final object byte length matches R2 HEAD and GET.
    pub(super) fn finish_length_only(self) -> Result<String> {
        if self.total != self.expected {
            return Err(AppError(StatusCode::BAD_GATEWAY, "存储对象长度校验失败".into()));
        }
        Ok(hex::encode(self.sha.finalize()))
    }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn unknown_sha_requires_real_md5_and_size() {
        let mut v = Integrity::new(3).unwrap(); v.update(b"abc").unwrap();
        assert_eq!(v.finish(None, Some("900150983cd24fb0d6963f7d28e17f72")).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let mut v = Integrity::new(3).unwrap(); v.update(b"abc").unwrap(); assert!(v.finish(None, None).is_err());
        let mut v = Integrity::new(3).unwrap(); v.update(b"abd").unwrap(); assert!(v.finish(None, Some("900150983cd24fb0d6963f7d28e17f72")).is_err());
        let mut v = Integrity::new(3).unwrap(); v.update(b"ab").unwrap(); assert!(v.finish(None, Some("187ef4436122d1cc2f40dc2b92f0eba0")).is_err());
        let mut v = Integrity::new(3).unwrap(); assert!(v.update(b"abcd").is_err());
        let mut v = Integrity::new(3).unwrap(); v.update(b"abc").unwrap();
        assert_eq!(v.finish_length_only().unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let mut v = Integrity::new(4).unwrap(); v.update(b"abc").unwrap();
        assert!(v.finish_length_only().is_err());
    }
    #[test] fn legacy_local_never_follows_symlinks() {
        let root = std::env::temp_dir().join(format!("rustpan-legacy-{}", crate::auth::random_hex(8)));
        std::fs::create_dir(&root).unwrap(); std::fs::write(root.join("ok"), b"abc").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", root.join("escape")).unwrap();
        let real = std::fs::canonicalize(&root).unwrap(); let path = real.to_str().unwrap();
        assert_eq!(open_beneath(path,"ok").unwrap().metadata().unwrap().len(),3);
        assert!(open_beneath(path,"escape").is_err()); assert!(open_beneath(path,"../escape").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
