//! Private, bounded Quark download cache. Authorization always runs before this module.
//! Range requests cache fixed blocks; eviction and expiry operate on entire objects.
use super::{quark, unavailable};
use crate::Result;
use axum::body::Bytes;
use futures_util::{Stream, StreamExt};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, future::Future, path::PathBuf, sync::{Arc, Mutex, OnceLock}, time::{Duration, SystemTime, UNIX_EPOCH}};
use tokio::{fs, io::{AsyncReadExt, AsyncSeekExt}, sync::{Mutex as AsyncMutex, OnceCell, OwnedSemaphorePermit, Semaphore}};

const LIMIT: u64 = 5 * 1024 * 1024 * 1024;
const TTL: u64 = 15 * 60 * 1000;
const BLOCK: u64 = 4 * 1024 * 1024;
static CACHE: OnceCell<Arc<Cache>> = OnceCell::const_new();
const BULK_BUFFERS:usize=15;
const SHORT_CACHE_SLOTS:usize=32;
const SHORT_CACHE_RANGE:u64=64*1024;
static BUFFERS: OnceLock<Arc<Semaphore>> = OnceLock::new();
static SHORT_BUFFERS: OnceLock<Arc<Semaphore>> = OnceLock::new();

struct BufferedBytes { bytes: Bytes, _permit: OwnedSemaphorePermit }
impl AsRef<[u8]> for BufferedBytes { fn as_ref(&self) -> &[u8] { &self.bytes } }

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64 }
fn valid_id(id: &str) -> bool { id.len() == 64 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) }
fn block_name(index: u64) -> String { format!("{index}.bin") }

#[derive(Default)]
struct Entry {
    accessed: u64,
    active: usize,
    bytes: u64,
    blocks: HashMap<u64, u64>,
    locks: HashMap<u64, Arc<AsyncMutex<()>>>,
}
#[derive(Default)]
struct State { entries: HashMap<String, Entry>, used: u64 }
struct Cache { _owner: Option<std::fs::File>, root: PathBuf, limit: u64, ttl: u64, state: Mutex<State> }

impl Cache {
    fn open(root: PathBuf, limit: u64, ttl: u64) -> std::io::Result<Arc<Self>> {
        std::fs::create_dir_all(&root)?;
        if !std::fs::symlink_metadata(&root)?.is_dir() { return Err(std::io::Error::other("invalid cache directory")); }
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
        }
        let mut state = State::default();
        for item in std::fs::read_dir(&root)? {
            let item = item?;
            let id = item.file_name().to_string_lossy().into_owned();
            if !valid_id(&id) || !item.file_type()?.is_dir() { continue; }
            let accessed = std::fs::read_to_string(item.path().join("access")).ok()
                .and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            let mut entry = Entry { accessed, ..Entry::default() };
            for block in std::fs::read_dir(item.path())? {
                let block = block?;
                if !block.file_type()?.is_file() { return Err(std::io::Error::other("invalid cache member")); }
                let name = block.file_name().to_string_lossy().into_owned();
                if let Some(index) = name.strip_suffix(".bin").and_then(|v| v.parse::<u64>().ok()) {
                    if name != block_name(index) { return Err(std::io::Error::other("invalid cache block")); }
                    let length = block.metadata()?.len();
                    if length > BLOCK { return Err(std::io::Error::other("oversized cache block")); }
                    entry.blocks.insert(index, length);
                    entry.bytes += length;
                } else if name.ends_with(".part") {
                    // Only this private cache's unfinished blocks are disposable.
                    std::fs::remove_file(block.path())?;
                } else if name != "access" { return Err(std::io::Error::other("unknown cache member")); }
            }
            state.used += entry.bytes;
            state.entries.insert(id, entry);
        }
        let cache = Arc::new(Self { _owner: None, root, limit, ttl, state: Mutex::new(state) });
        cache.prune_locked(&mut cache.state.lock().unwrap(), now(), 0)?;
        Ok(cache)
    }

    fn prune_locked(&self, state: &mut State, at: u64, incoming: u64) -> std::io::Result<()> {
        let mut ordered: Vec<_> = state.entries.iter().filter(|(_, e)| e.active == 0)
            .map(|(id, e)| (id.clone(), e.accessed)).collect();
        ordered.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        for (id, accessed) in ordered {
            if at.saturating_sub(accessed) < self.ttl && state.used.saturating_add(incoming) <= self.limit { continue; }
            match std::fs::remove_dir_all(self.root.join(&id)) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
            if let Some(entry) = state.entries.remove(&id) { state.used -= entry.bytes; }
        }
        Ok(())
    }

    fn begin(self: &Arc<Self>, identity: &str) -> std::io::Result<Handle> { self.begin_at(identity, now()) }
    fn begin_at(self: &Arc<Self>, identity: &str, at: u64) -> std::io::Result<Handle> {
        let id = hex::encode(Sha256::digest(identity.as_bytes()));
        let mut state = self.state.lock().unwrap();
        self.prune_locked(&mut state, at, 0)?;
        let directory = self.root.join(&id);
        std::fs::create_dir_all(&directory)?;
        std::fs::write(directory.join("access"), at.to_string())?;
        let entry = state.entries.entry(id.clone()).or_default();
        entry.accessed = at;
        entry.active += 1;
        Ok(Handle(Arc::new(Lease { cache: self.clone(), id })))
    }
}

struct Lease { cache: Arc<Cache>, id: String }
impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self.cache.state.lock().unwrap();
        if let Some(entry) = state.entries.get_mut(&self.id) {
            entry.active -= 1;
            // Protect long downloads until the stream has finished or been cancelled.
            entry.accessed = now();
            let _ = std::fs::write(self.cache.root.join(&self.id).join("access"), entry.accessed.to_string());
        }
    }
}
#[derive(Clone)]
pub(super) struct Handle(Arc<Lease>);

// Reservations include in-flight .part files, and are released on failure or cancellation.
struct Reservation { cache: Arc<Cache>, id: String, bytes: u64, path: PathBuf, committed: bool }
impl Drop for Reservation {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_file(&self.path);
            let mut state = self.cache.state.lock().unwrap();
            state.used -= self.bytes;
            if let Some(entry) = state.entries.get_mut(&self.id) { entry.bytes -= self.bytes; }
        }
    }
}

impl Handle {
    pub(super) fn complete_range(&self, start: u64, len: u64, total: u64) -> bool {
        let state = self.0.cache.state.lock().unwrap();
        let entry = &state.entries[&self.0.id];
        if len == 0 { return false; }
        (start / BLOCK..=(start + len - 1) / BLOCK).all(|i| entry.blocks.get(&i) == Some(&BLOCK.min(total - i * BLOCK)))
    }

    // Read only the requested cached bytes. Slow multi-MiB streams cannot hold
    // this budget; 15*4MiB + 32*64KiB stays below the former 16*4MiB cap.
    pub(super) async fn small_cached_range(&self,start:u64,len:u64,total:u64)->Option<Bytes>{
        if len==0||len>SHORT_CACHE_RANGE||start>total||len>total-start||!self.complete_range(start,len,total){return None}
        let permit=SHORT_BUFFERS.get_or_init(||Arc::new(Semaphore::new(SHORT_CACHE_SLOTS))).clone().try_acquire_owned().ok()?;
        let mut output=vec![0u8;len as usize];let mut written=0usize;
        while written<output.len(){
            let cursor=start+written as u64;let index=cursor/BLOCK;let offset=cursor%BLOCK;let expected=BLOCK.min(total-index*BLOCK);let path=self.0.cache.root.join(&self.0.id).join(block_name(index));
            let meta=fs::symlink_metadata(&path).await.ok()?;if !meta.is_file()||meta.len()!=expected{return None}
            let mut file=fs::File::open(path).await.ok()?;file.seek(std::io::SeekFrom::Start(offset)).await.ok()?;
            let count=((expected-offset)as usize).min(output.len()-written);file.read_exact(&mut output[written..written+count]).await.ok()?;written+=count;
        }
        Some(Bytes::from_owner(BufferedBytes{bytes:Bytes::from(output),_permit:permit}))
    }

    async fn block<F, Fut>(&self, index: u64, length: u64, fetch: F) -> Result<Bytes>
    where F: FnOnce() -> Fut, Fut: Future<Output = Result<Bytes>> {
        let cache = &self.0.cache;
        let lock = {
            let mut state = cache.state.lock().unwrap();
            state.entries.get_mut(&self.0.id).unwrap().locks.entry(index).or_default().clone()
        };
        let _guard = lock.lock().await;
        let path = cache.root.join(&self.0.id).join(block_name(index));
        let recorded = cache.state.lock().unwrap().entries[&self.0.id].blocks.get(&index).copied();
        if let Some(old) = recorded {
            if old == length && let Ok(meta) = fs::symlink_metadata(&path).await {
                if meta.is_file() && meta.len() == length {
                    if let Ok(bytes) = fs::read(&path).await {
                        if bytes.len() as u64 == length { return Ok(Bytes::from(bytes)); }
                    }
                }
            }
            let mut state = cache.state.lock().unwrap();
            // Refetch a missing/truncated block; never return a partially written file.
            std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(|_| unavailable())?;
            state.entries.get_mut(&self.0.id).unwrap().blocks.remove(&index);
            state.entries.get_mut(&self.0.id).unwrap().bytes -= old;
            state.used -= old;
        }
        let mut reservation = {
            let mut state = cache.state.lock().unwrap();
            cache.prune_locked(&mut state, now(), length).map_err(|_| unavailable())?;
            if length <= cache.limit && state.used.saturating_add(length) <= cache.limit {
                state.used += length;
                state.entries.get_mut(&self.0.id).unwrap().bytes += length;
                Some(Reservation { cache: cache.clone(), id: self.0.id.clone(), bytes: length,
                    path: path.with_extension("part"), committed: false })
            } else { None }
        };
        let bytes = fetch().await?;
        if bytes.len() as u64 != length { return Err(unavailable()); }
        if let Some(ref mut reservation) = reservation {
            // Commit without an await: cancellation cannot complete a rename after
            // the reservation has been released and leave unaccounted bytes behind.
            let write = (|| -> std::io::Result<()> {
                use std::io::Write;
                let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&reservation.path)?;
                file.write_all(&bytes)?;
                file.flush()?;
                drop(file);
                std::fs::rename(&reservation.path, &path)
            })();
            if write.is_ok() {
                cache.state.lock().unwrap().entries.get_mut(&self.0.id).unwrap().blocks.insert(index, length);
                reservation.committed = true;
            } else { tracing::warn!("download cache write failed; delivering remote bytes"); }
        }
        Ok(bytes)
    }

    pub(super) fn chunks(&self, q: quark::Quark, key: String, start: u64, len: u64, total: u64)
        -> impl Stream<Item = Result<Bytes>> + Send + 'static {
        let handle = self.clone();
        let end = start + len;
        let blocks = if len == 0 { 0..0 } else { start / BLOCK..(end - 1) / BLOCK + 1 };
        futures_util::stream::iter(blocks).map(move |index| {
            let handle = handle.clone(); let q = q.clone(); let key = key.clone();
            async move {
                // The permit follows the actual bytes through Axum and slow clients,
                // bounding cache-hit memory as well as remote fetch memory.
                let permit = BUFFERS.get_or_init(|| Arc::new(Semaphore::new(BULK_BUFFERS))).clone()
                    .acquire_owned().await.map_err(|_| unavailable())?;
                let offset = index * BLOCK;
                let length = BLOCK.min(total - offset);
                let bytes = handle.block(index, length, || async move {
                    let stream = q.parallel_chunks(&key, offset, length, total);
                    tokio::pin!(stream);
                    let mut bytes = Vec::with_capacity(length as usize);
                    while let Some(chunk) = stream.next().await { bytes.extend_from_slice(&chunk?); }
                    Ok(Bytes::from(bytes))
                }).await?;
                let bytes = bytes.slice((start.saturating_sub(offset)) as usize..(end - offset).min(length) as usize);
                Ok(Bytes::from_owner(BufferedBytes { bytes, _permit: permit }))
            }
        }).buffered(4)
    }
}

// 0.1.3 does not participate in locking. Never scan its in-flight blocks.
fn open_shared(root: PathBuf) -> std::io::Result<Arc<Cache>> {
    std::fs::create_dir_all(&root)?;
    let owner = std::fs::File::options().create(true).truncate(false).write(true).open(root.join(".owner"))?;
    owner.try_lock()?;
    let mut cache = Cache::open(root, LIMIT, TTL)?;
    Arc::get_mut(&mut cache).unwrap()._owner = Some(owner);
    Ok(cache)
}
async fn global() -> Result<Arc<Cache>> {
    CACHE.get_or_try_init(|| async {
        tokio::task::spawn_blocking(|| open_shared(crate::pan_files::data_root().join("download-cache-v2")))
            .await.map_err(|_| unavailable())?.map_err(|_| unavailable())
    }).await.cloned()
}
pub(super) async fn begin(identity: &str) -> Option<Handle> {
    match global().await.and_then(|cache| cache.begin(identity).map_err(|_| unavailable())) {
        Ok(handle) => Some(handle),
        Err(_) => { tracing::warn!("download cache unavailable; using origin"); None }
    }
}
pub(super) fn start() {
    crate::drain::spawn(async {
        let mut timer = tokio::time::interval(Duration::from_secs(30));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        while crate::drain::tick(&mut timer).await {
            if let Ok(cache) = global().await {
                let result = tokio::task::spawn_blocking(move || cache.prune_locked(&mut cache.state.lock().unwrap(), now(), 0)).await;
                if !matches!(result, Ok(Ok(()))) { tracing::warn!("download cache cleanup deferred"); }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[test]
    fn second_process_cannot_prune_live_blocks() {
        let root = std::env::temp_dir().join(crate::auth::random_hex(16));
        let owner = open_shared(root.clone()).unwrap();
        let folder = root.join("a".repeat(64));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("active.part"), b"partial").unwrap();
        assert!(open_shared(root.clone()).is_err());
        assert!(folder.join("active.part").exists());
        drop(owner);
        drop(open_shared(root.clone()).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }
    fn cache(limit: u64, ttl: u64) -> Arc<Cache> {
        Cache::open(std::env::temp_dir().join(format!("rustpan-download-test-{}", crate::auth::random_hex(8))), limit, ttl).unwrap()
    }
    async fn put(handle: &Handle, index: u64, bytes: &'static [u8]) -> Bytes {
        handle.block(index, bytes.len() as u64, || async { Ok(Bytes::from_static(bytes)) }).await.unwrap()
    }
    #[tokio::test]
    async fn cached_short_range_survives_slow_bulk_streams_and_rejects_truncation(){
        assert!(BULK_BUFFERS as u64*BLOCK+SHORT_CACHE_SLOTS as u64*SHORT_CACHE_RANGE<=16*BLOCK);
        let cache=cache(12,TTL);let handle=cache.begin("slow-stream-regression").unwrap();put(&handle,0,b"abcdef").await;
        let pool=BUFFERS.get_or_init(||Arc::new(Semaphore::new(BULK_BUFFERS))).clone();let slow=pool.acquire_many_owned(BULK_BUFFERS as u32).await.unwrap();
        let bytes=tokio::time::timeout(Duration::from_millis(500),handle.small_cached_range(1,3,6)).await.unwrap().unwrap();assert_eq!(&bytes[..],b"bcd");drop(bytes);
        assert!(handle.small_cached_range(7,1,6).await.is_none());assert!(handle.small_cached_range(0,SHORT_CACHE_RANGE+1,SHORT_CACHE_RANGE+1).await.is_none());
        std::fs::write(cache.root.join(&handle.0.id).join("0.bin"),b"short").unwrap();assert!(handle.small_cached_range(0,3,6).await.is_none());
        drop(slow);drop(handle);std::fs::remove_dir_all(&cache.root).unwrap();
    }
    #[tokio::test]
    async fn concurrent_requests_fetch_once_and_restart_reuses_bytes() {
        let cache = cache(12, TTL); let a = cache.begin("pool:object:size:digest").unwrap();
        let b = cache.begin("pool:object:size:digest").unwrap(); let count = Arc::new(AtomicUsize::new(0));
        let fetch = || async { count.fetch_add(1, Ordering::SeqCst); tokio::time::sleep(Duration::from_millis(10)).await; Ok(Bytes::from_static(b"abcdef")) };
        let (x, y) = tokio::join!(a.block(0, 6, fetch), b.block(0, 6, fetch));
        assert_eq!(x.unwrap(), y.unwrap()); assert_eq!(count.load(Ordering::SeqCst), 1);
        drop(a); drop(b);
        let reopened = Cache::open(cache.root.clone(), 12, TTL).unwrap(); let h = reopened.begin("pool:object:size:digest").unwrap();
        assert_eq!(h.block(0, 6, || async { panic!("cache hit must not fetch origin") }).await.unwrap(), b"abcdef"[..]);
        drop(h); std::fs::remove_dir_all(&cache.root).unwrap();
    }
    #[tokio::test]
    async fn sliding_expiry_and_lru_evict_entire_oldest_file() {
        let cache = cache(12, TTL);
        let a = cache.begin("a").unwrap(); put(&a, 0, b"abcdef").await; drop(a);
        let b = cache.begin("b").unwrap(); put(&b, 0, b"ghijkl").await; drop(b);
        { let mut state = cache.state.lock().unwrap(); state.entries.get_mut(&hex::encode(Sha256::digest(b"a"))).unwrap().accessed = now() - 200; state.entries.get_mut(&hex::encode(Sha256::digest(b"b"))).unwrap().accessed = now() - 100; }
        let a = cache.begin("a").unwrap(); drop(a); // New access makes a the newest file.
        let c = cache.begin("c").unwrap(); put(&c, 0, b"mnopqr").await; drop(c);
        assert!(cache.state.lock().unwrap().entries.contains_key(&hex::encode(Sha256::digest(b"a"))));
        assert!(!cache.state.lock().unwrap().entries.contains_key(&hex::encode(Sha256::digest(b"b"))));
        let a_id = hex::encode(Sha256::digest(b"a"));
        let accessed = cache.state.lock().unwrap().entries[&a_id].accessed;
        cache.prune_locked(&mut cache.state.lock().unwrap(), accessed + TTL - 1, 0).unwrap();
        assert!(cache.state.lock().unwrap().entries.contains_key(&a_id));
        cache.prune_locked(&mut cache.state.lock().unwrap(), accessed + TTL + 1, 0).unwrap();
        assert!(!cache.state.lock().unwrap().entries.contains_key(&a_id));
        std::fs::remove_dir_all(&cache.root).unwrap();
    }
    #[tokio::test]
    async fn capacity_includes_inflight_and_does_not_evict_active_downloads() {
        let cache = cache(6, TTL); let a = cache.begin("a").unwrap(); let b = cache.begin("b").unwrap();
        put(&a, 0, b"abcdef").await; put(&b, 0, b"ghijkl").await;
        assert_eq!(cache.state.lock().unwrap().used, 6); // b delivered without a cache allocation.
        assert!(cache.state.lock().unwrap().entries[&b.0.id].blocks.is_empty());
        cache.prune_locked(&mut cache.state.lock().unwrap(), now() + TTL + 1, 0).unwrap();
        assert!(cache.state.lock().unwrap().entries.contains_key(&a.0.id));
        drop(a); put(&b, 0, b"ghijkl").await;
        assert_eq!(cache.state.lock().unwrap().used, 6);
        drop(b); std::fs::remove_dir_all(&cache.root).unwrap();
    }
    #[tokio::test]
    async fn failures_cancelled_fetches_and_truncated_blocks_are_never_cache_hits() {
        let cache = cache(12, TTL); let a = cache.begin("a").unwrap();
        assert!(a.block(0, 6, || async { Ok(Bytes::from_static(b"bad")) }).await.is_err());
        assert_eq!(cache.state.lock().unwrap().used, 0);
        assert!(tokio::time::timeout(Duration::from_millis(10), a.block(0, 6, || std::future::pending())).await.is_err());
        assert_eq!(cache.state.lock().unwrap().used, 0);
        put(&a, 0, b"abcdef").await;
        std::fs::write(cache.root.join(&a.0.id).join("0.bin"), b"short").unwrap();
        assert_eq!(put(&a, 0, b"ghijkl").await, b"ghijkl"[..]);
        assert_eq!(cache.state.lock().unwrap().used, 6);
        assert!(cache.begin("different-pool:a").unwrap().0.id != a.0.id);
        drop(a); std::fs::remove_dir_all(&cache.root).unwrap();
    }
    #[tokio::test]
    async fn range_blocks_and_stripes_reuse_origin_bytes_with_exact_boundaries() {
        use axum::{Router, extract::{Path, State}, http::{HeaderMap, StatusCode, header}, routing::get};
        struct Origin { bytes: Vec<u8>, requests: AtomicUsize }
        async fn endpoint(State(origin): State<Arc<Origin>>, Path(key): Path<String>, headers: HeaderMap)
            -> (StatusCode, HeaderMap, Vec<u8>) {
            origin.requests.fetch_add(1, Ordering::SeqCst);
            let size = origin.bytes.len() as u64;
            let (base, total) = if let Some(index) = key.rsplit_once(".part").and_then(|(_, i)| i.parse::<u64>().ok()) {
                let width = size.div_ceil(4); (index * width, (size - index * width).min(width))
            } else { (0, size) };
            let (a, b) = headers[header::RANGE].to_str().unwrap().strip_prefix("bytes=").unwrap().split_once('-').unwrap();
            let a = a.parse::<u64>().unwrap(); let b = b.parse::<u64>().unwrap();
            let mut out = HeaderMap::new();
            out.insert(header::CONTENT_RANGE, format!("bytes {a}-{b}/{total}").parse().unwrap());
            (StatusCode::PARTIAL_CONTENT, out, origin.bytes[(base + a) as usize..=(base + b) as usize].to_vec())
        }
        let origin = Arc::new(Origin { bytes: (0..BLOCK * 2 + 17).map(|n| (n % 251) as u8).collect(), requests: AtomicUsize::new(0) });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = reqwest::Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let app = Router::new().route("/{*key}", get(endpoint)).with_state(origin.clone());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let q = quark::test_connection(base);
        let cache = cache(BLOCK * 3, TTL);
        for key in ["rustpan/v1/object", "rustpan/v1/object.ml4"] {
            let h = cache.begin(key).unwrap();
            let start = BLOCK - 7; let len = 29; let total = origin.bytes.len() as u64;
            let blocks: Vec<_> = h.chunks(q.clone(), key.into(), start, len, total).collect().await;
            let result: Vec<_> = blocks.into_iter().flat_map(|v| v.unwrap().to_vec()).collect();
            assert_eq!(result, origin.bytes[start as usize..(start + len) as usize]);
            assert!(h.complete_range(start, len, total));
            let requests = origin.requests.load(Ordering::SeqCst);
            let blocks: Vec<_> = h.chunks(q.clone(), key.into(), start + 1, len - 2, total).collect().await;
            let result: Vec<_> = blocks.into_iter().flat_map(|v| v.unwrap().to_vec()).collect();
            assert_eq!(result, origin.bytes[(start + 1) as usize..(start + len - 1) as usize]);
            assert_eq!(origin.requests.load(Ordering::SeqCst), requests, "overlapping range must not request Quark again");
            drop(h);
        }
        server.abort(); std::fs::remove_dir_all(&cache.root).unwrap();
    }
}
