//! Two-tier HTTP and artwork cache with background prefetching.
//!
//! Catalog, meta and stream-addon reads go through [`CachedHttp`]; fetched artwork bytes go
//! through [`get_fresh`]/[`put`]. Entries live in memory and on disk (atomic files under the
//! first writable cache root), so a relaunch is instant and a failed refresh falls back to the
//! stale copy. TorBox account calls keep their own transport and are never cached here.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use nuvio_data::{FetchError, Http, NetHttp};

const MEM_MAX_BYTES: usize = 24 * 1024 * 1024;
const DISK_MAX_BYTES: u64 = 160 * 1024 * 1024;
const DISK_TARGET_BYTES: u64 = 120 * 1024 * 1024;
const DISK_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);
const MAX_CACHE_BODY: usize = 8 * 1024 * 1024;

struct MemEntry {
    bytes: Arc<[u8]>,
    fetched: Instant,
    ttl: Duration,
}

static MEM: OnceLock<Mutex<HashMap<String, MemEntry>>> = OnceLock::new();
static MEM_BYTES: AtomicU64 = AtomicU64::new(0);
static PUTS: AtomicU64 = AtomicU64::new(0);
static PREFETCHING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn mem() -> &'static Mutex<HashMap<String, MemEntry>> {
    MEM.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ttl_for(url: &str) -> Duration {
    if url.contains("metahub.space") || url.contains("tmdb.org") || url.contains("/images/") {
        Duration::from_secs(7 * 24 * 3600)
    } else if url.contains("/stream/") {
        Duration::from_secs(3 * 60)
    } else if url.contains("/catalog/") {
        Duration::from_secs(15 * 60)
    } else if url.contains("/meta/") {
        Duration::from_secs(6 * 3600)
    } else {
        Duration::from_secs(30 * 60)
    }
}

fn hash_url(url: &str) -> String {
    let mut a = 0xcbf29ce484222325u64;
    let mut b = 0x9e3779b97f4a7c15u64;
    for (i, byte) in url.bytes().enumerate() {
        a ^= u64::from(byte).wrapping_add((i as u64).wrapping_mul(0x9e37));
        a = a.wrapping_mul(0x100000001b3);
        b ^= u64::from(byte) ^ ((i as u64) << 7);
        b = b.wrapping_mul(0x100000001b3).rotate_left(13);
    }
    format!("{a:016x}{b:016x}")
}

/// First writable cache root: `NUVIO_CACHE_DIR`, a persistent TV directory, or the runtime dir.
fn cache_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("NUVIO_CACHE_DIR") {
        let path = PathBuf::from(dir);
        if fs::create_dir_all(&path).is_ok() {
            return Some(path);
        }
    }
    let mut candidates = vec![
        PathBuf::from("/media/developer/space.nuviors.webos-cache"),
        nuvio_base::paths::runtime_dir().join("cache"),
    ];
    if let Some(tmp) = std::env::temp_dir().to_str().map(PathBuf::from) {
        candidates.push(tmp.join("nuvio-cache"));
    }
    candidates
        .into_iter()
        .find(|path| fs::create_dir_all(path).is_ok())
}

pub fn data_root() -> Option<PathBuf> {
    cache_root()
}

fn cache_path(url: &str) -> Option<PathBuf> {
    Some(
        cache_root()?
            .join("v1")
            .join(format!("{}.bin", hash_url(url))),
    )
}

/// Fresh copy from memory or disk. Expired entries are ignored (see [`get_stale`]).
pub fn get_fresh(url: &str) -> Option<Vec<u8>> {
    let ttl = ttl_for(url);
    {
        let map = mem().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = map.get(url) {
            if entry.fetched.elapsed() < entry.ttl {
                return Some(entry.bytes.to_vec());
            }
        }
    }
    let path = cache_path(url)?;
    let meta = fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    if age > ttl {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    remember(url, bytes.clone(), ttl);
    Some(bytes)
}

/// Any cached copy, even expired (used when the network fails).
pub fn get_stale(url: &str) -> Option<Vec<u8>> {
    {
        let map = mem().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = map.get(url) {
            return Some(entry.bytes.to_vec());
        }
    }
    let path = cache_path(url)?;
    let bytes = fs::read(path).ok()?;
    let ttl = ttl_for(url);
    remember(url, bytes.clone(), ttl);
    Some(bytes)
}

fn remember(url: &str, bytes: Vec<u8>, ttl: Duration) {
    let len = bytes.len();
    let arc: Arc<[u8]> = bytes.into();
    let mut map = mem().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(old) = map.insert(
        url.to_owned(),
        MemEntry {
            bytes: arc,
            fetched: Instant::now(),
            ttl,
        },
    ) {
        let old_len = old.bytes.len() as u64;
        MEM_BYTES.fetch_sub(old_len, Ordering::Relaxed);
    }
    MEM_BYTES.fetch_add(len as u64, Ordering::Relaxed);
    // Trim oldest-ish memory entries when over budget (map order is arbitrary; enough to bound).
    while MEM_BYTES.load(Ordering::Relaxed) as usize > MEM_MAX_BYTES && map.len() > 1 {
        let Some(key) = map
            .iter()
            .min_by_key(|(_, entry)| entry.fetched)
            .map(|(key, _)| key.clone())
        else {
            break;
        };
        if let Some(removed) = map.remove(&key) {
            MEM_BYTES.fetch_sub(removed.bytes.len() as u64, Ordering::Relaxed);
        }
    }
}

/// Store bytes in memory and on disk (best effort; failures never break a fetch).
pub fn put(url: &str, bytes: &[u8]) {
    if bytes.len() > MAX_CACHE_BODY {
        return;
    }
    remember(url, bytes.to_vec(), ttl_for(url));
    let Some(path) = cache_path(url) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, &path);
    } else {
        let _ = fs::remove_file(&tmp);
    }
    if PUTS.fetch_add(1, Ordering::Relaxed) % 64 == 1 {
        prune_disk();
    }
}

fn prune_disk() {
    let Some(root) = cache_root() else {
        return;
    };
    let dir = root.join("v1");
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let now = SystemTime::now();
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(now);
        if now.duration_since(modified).unwrap_or_default() > DISK_MAX_AGE {
            let _ = fs::remove_file(entry.path());
            continue;
        }
        files.push((entry.path(), meta.len(), modified));
    }
    let total: u64 = files.iter().map(|(_, len, _)| *len).sum();
    if total <= DISK_MAX_BYTES {
        return;
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    let mut size = total;
    for (path, len, _) in files {
        if size <= DISK_TARGET_BYTES {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            size = size.saturating_sub(len);
        }
    }
}

/// Caching text transport for Cinemeta and the stream addon (`Http`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CachedHttp;

impl Http for CachedHttp {
    fn get(&self, url: &str) -> Result<String, FetchError> {
        if let Some(bytes) = get_fresh(url) {
            if let Ok(text) = String::from_utf8(bytes) {
                return Ok(text);
            }
        }
        match NetHttp.get(url) {
            Ok(text) => {
                put(url, text.as_bytes());
                Ok(text)
            }
            Err(err) => {
                if let Some(bytes) = get_stale(url) {
                    if let Ok(text) = String::from_utf8(bytes) {
                        return Ok(text);
                    }
                }
                Err(err)
            }
        }
    }
}

fn prefetch_key(kind: &str, id: &str) -> String {
    format!("{kind}/{id}")
}

/// Warm metadata for a list of `(kind, id)` entries, capped and sequential per batch.
pub fn prefetch_meta_batch(items: Vec<(String, String)>) {
    let mut unique = HashSet::new();
    let list: Vec<(String, String)> = items
        .into_iter()
        .filter(|(kind, id)| !id.is_empty() && unique.insert(format!("{kind}/{id}")))
        .take(8)
        .collect();
    if list.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for (kind, id) in list {
            let key = prefetch_key(&kind, &id);
            {
                let mut set = PREFETCHING
                    .get_or_init(|| Mutex::new(HashSet::new()))
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if !set.insert(key.clone()) {
                    continue;
                }
            }
            let _ = nuvio_data::fetch_meta(&CachedHttp, nuvio_data::url::CINEMETA_BASE, &kind, &id);
            let mut set = PREFETCHING
                .get_or_init(|| Mutex::new(HashSet::new()))
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            set.remove(&key);
        }
    });
}

/// Warm raw artwork bytes (`poster`, `background`) into the byte cache in the background.
/// URLs already fresh or in flight are skipped synchronously; no worker is spawned when nothing
/// new needs fetching.
pub fn prefetch_images(urls: Vec<String>) {
    let mut todo: Vec<(String, String)> = Vec::new();
    let mut set = PREFETCHING
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    for url in urls.into_iter().filter(|url| !url.is_empty()).take(12) {
        let key = format!("img:{url}");
        if get_fresh(&url).is_some() || !set.insert(key.clone()) {
            continue;
        }
        todo.push((url, key));
    }
    drop(set);
    if todo.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for (url, key) in todo {
            if nuvio_net::net::global_init() && nuvio_net::net::available() {
                if let Ok(resp) = nuvio_net::net::https_get_public_bounded(&url, 6 * 1024 * 1024) {
                    if resp.ok() {
                        put(&url, &resp.body);
                    }
                }
            }
            let mut set = PREFETCHING
                .get_or_init(|| Mutex::new(HashSet::new()))
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            set.remove(&key);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_stable_and_distinct() {
        let a = hash_url("https://v3-cinemeta.strem.io/meta/movie/tt0111161.json");
        let b = hash_url("https://v3-cinemeta.strem.io/meta/movie/tt0111160.json");
        assert_eq!(
            a,
            hash_url("https://v3-cinemeta.strem.io/meta/movie/tt0111161.json")
        );
        assert_ne!(a, b);
        assert_eq!(a.len(), 32);
    }

    #[test]
    fn ttl_classifies_urls() {
        assert!(ttl_for("https://images.metahub.space/poster/x.jpg") > Duration::from_secs(3600));
        assert!(ttl_for("https://addon/stream/movie/x.json") <= Duration::from_secs(300));
        assert_eq!(
            ttl_for("https://v3-cinemeta.strem.io/meta/movie/x.json"),
            Duration::from_secs(6 * 3600)
        );
    }
}
