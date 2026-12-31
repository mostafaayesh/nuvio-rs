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

#[derive(Default)]
struct NetCat {
    requests: u64,
    bytes: u64,
}

#[derive(Default)]
struct NetTotals {
    requests: u64,
    bytes: u64,
    cache_hits: u64,
    stale_hits: u64,
    duplicates: u64,
    meta: NetCat,
    catalog: NetCat,
    stream: NetCat,
    art: NetCat,
    other: NetCat,
    seen: HashSet<String>,
}

static NET: OnceLock<Mutex<NetTotals>> = OnceLock::new();

fn net() -> &'static Mutex<NetTotals> {
    NET.get_or_init(|| Mutex::new(NetTotals::default()))
}

fn net_cat(url: &str) -> u8 {
    if url.contains("metahub.space") || url.contains("/images/") || url.contains("tmdb") {
        3
    } else if url.contains("/stream/") {
        2
    } else if url.contains("/catalog/") {
        1
    } else if url.contains("/meta/") {
        0
    } else {
        4
    }
}

/// Record one real network fetch (cache miss) and its response size.
pub fn note_network(url: &str, bytes: usize) {
    let mut n = net().lock().unwrap_or_else(|p| p.into_inner());
    n.requests += 1;
    n.bytes += bytes as u64;
    if !n.seen.insert(url.to_owned()) {
        n.duplicates += 1;
    }
    if n.seen.len() > 2048 {
        n.seen.clear();
    }
    let cat = match net_cat(url) {
        0 => &mut n.meta,
        1 => &mut n.catalog,
        2 => &mut n.stream,
        3 => &mut n.art,
        _ => &mut n.other,
    };
    cat.requests += 1;
    cat.bytes += bytes as u64;
}

fn note_cache_hit() {
    net().lock().unwrap_or_else(|p| p.into_inner()).cache_hits += 1;
}

/// Public alias for artwork fetches that fall back to a stale cache copy.
pub fn note_stale_cache_hit() {
    note_stale_hit();
}

fn note_stale_hit() {
    net().lock().unwrap_or_else(|p| p.into_inner()).stale_hits += 1;
}

/// Network + cache counters for the profile summary line (`key=value` pairs).
pub fn net_profile_fields() -> String {
    let n = net().lock().unwrap_or_else(|p| p.into_inner());
    format!(
        "net_requests={} net_bytes={} net_duplicates={} net_cache_hits={} net_stale_hits={} net_revalidated={} \
         net_meta_requests={} net_catalog_requests={} net_stream_requests={} net_art_requests={} net_other_requests={}",
        n.requests,
        n.bytes,
        n.duplicates,
        n.cache_hits,
        n.stale_hits,
        REVALIDATIONS.load(Ordering::Relaxed),
        n.meta.requests,
        n.catalog.requests,
        n.stream.requests,
        n.art.requests,
        n.other.requests
    )
}

struct MemEntry {
    bytes: Arc<[u8]>,
    fetched: Instant,
    ttl: Duration,
}

static MEM: OnceLock<Mutex<HashMap<String, MemEntry>>> = OnceLock::new();
static MEM_BYTES: AtomicU64 = AtomicU64::new(0);
static PUTS: AtomicU64 = AtomicU64::new(0);
static REVALIDATIONS: AtomicU64 = AtomicU64::new(0);
static WRITE_SEQ: AtomicU64 = AtomicU64::new(0);
static ETAGS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static IN_FLIGHT: OnceLock<(Mutex<HashSet<String>>, std::sync::Condvar)> = OnceLock::new();
static NEGATIVE: OnceLock<Mutex<HashMap<String, (Instant, FetchError)>>> = OnceLock::new();
const NEGATIVE_TTL: Duration = Duration::from_secs(20);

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
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(resolve_cache_root).clone()
}

fn resolve_cache_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("NUVIO_CACHE_DIR") {
        let path = PathBuf::from(dir);
        if fs::create_dir_all(&path).is_ok() {
            return Some(path);
        }
    }
    let mut candidates = crate::platform::cache_dirs();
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

/// Fresh shared bytes from memory or disk (no copy on memory hits).
pub fn get_fresh_arc(url: &str) -> Option<Arc<[u8]>> {
    let ttl = ttl_for(url);
    {
        let map = mem().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = map.get(url) {
            if entry.fetched.elapsed() < entry.ttl {
                note_cache_hit();
                return Some(entry.bytes.clone());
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
    let bytes: Arc<[u8]> = fs::read(&path).ok()?.into();
    let fetched = Instant::now().checked_sub(age).unwrap_or_else(Instant::now);
    remember(url, bytes.clone(), ttl, fetched);
    note_cache_hit();
    Some(bytes)
}

/// Any cached shared copy, even expired (used when the network fails).
pub fn get_stale_arc(url: &str) -> Option<Arc<[u8]>> {
    {
        let map = mem().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = map.get(url) {
            return Some(entry.bytes.clone());
        }
    }
    let path = cache_path(url)?;
    let bytes: Arc<[u8]> = fs::read(path).ok()?.into();
    // Stale promotion must not grant a new full TTL.
    remember(url, bytes.clone(), Duration::ZERO, Instant::now());
    Some(bytes)
}

fn remember(url: &str, arc: Arc<[u8]>, ttl: Duration, fetched: Instant) {
    let len = arc.len();
    let mut map = mem().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(old) = map.insert(
        url.to_owned(),
        MemEntry {
            bytes: arc,
            fetched,
            ttl,
        },
    ) {
        let old_len = old.bytes.len() as u64;
        MEM_BYTES.fetch_sub(old_len, Ordering::Relaxed);
    }
    MEM_BYTES.fetch_add(len as u64, Ordering::Relaxed);
    // Trim oldest memory entries when over budget: one sort by fetch time, then remove until
    // under the limit (avoids rescanning the whole map per eviction).
    if MEM_BYTES.load(Ordering::Relaxed) as usize > MEM_MAX_BYTES && map.len() > 1 {
        let mut order: Vec<(String, Instant)> = map
            .iter()
            .map(|(key, entry)| (key.clone(), entry.fetched))
            .collect();
        order.sort_by_key(|(_, fetched)| *fetched);
        let mut total = MEM_BYTES.load(Ordering::Relaxed) as usize;
        for (key, _) in order {
            if total <= MEM_MAX_BYTES || map.len() <= 1 {
                break;
            }
            if let Some(removed) = map.remove(&key) {
                let len = removed.bytes.len();
                total = total.saturating_sub(len);
                MEM_BYTES.fetch_sub(len as u64, Ordering::Relaxed);
            }
        }
    }
}

/// Leave a safety margin on the shared webOS partition before adding a cache file.
#[cfg(unix)]
fn has_free_space(dir: &std::path::Path, min_free: u64) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = CString::new(dir.as_os_str().as_bytes()) else {
        return false;
    };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return true;
    }
    (st.f_bavail as u64).saturating_mul(st.f_frsize as u64) >= min_free
}

#[cfg(not(unix))]
fn has_free_space(_dir: &std::path::Path, _min_free: u64) -> bool {
    true
}

/// Store bytes in memory and on disk (best effort; failures never break a fetch).
pub fn put(url: &str, bytes: &[u8]) {
    if bytes.len() > MAX_CACHE_BODY {
        return;
    }
    remember(url, Arc::from(bytes), ttl_for(url), Instant::now());
    let Some(path) = cache_path(url) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Some(parent) = path.parent() {
        if !has_free_space(parent, 16 * 1024 * 1024) {
            return;
        }
    }
    let tmp = path.with_extension(format!(
        "tmp{}-{}",
        std::process::id(),
        WRITE_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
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

/// GET with memory ETag validator. A 304 refreshes the cached body and returns it; a 3xx or
/// transport problem falls back to the normal NetHttp fetch.
fn conditional_text_fetch(url: &str) -> Result<String, FetchError> {
    if !nuvio_net::net::global_init() || !nuvio_net::net::available() {
        return NetHttp.get(url);
    }
    let etag = ETAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(url)
        .cloned();
    let result = if let Some(tag) = etag {
        nuvio_net::net::https_get_public_conditional(url, 8 * 1024 * 1024, &tag)
    } else {
        nuvio_net::net::https_get_public_bounded(url, 8 * 1024 * 1024)
    };
    let Ok(resp) = result else {
        return NetHttp.get(url);
    };
    if (300..400).contains(&resp.status) {
        // The redirect path forbids caller headers; forget the validator and do a normal GET.
        ETAGS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(url);
        return NetHttp.get(url);
    }
    if resp.status == 304 {
        REVALIDATIONS.fetch_add(1, Ordering::Relaxed);
        if let Some(bytes) = get_stale_arc(url) {
            if let Ok(text) = std::str::from_utf8(&bytes) {
                put(url, &bytes);
                return Ok(text.to_owned());
            }
        }
        ETAGS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(url);
        return NetHttp.get(url);
    }
    if !resp.ok() {
        return Err(FetchError::Status(resp.status));
    }
    {
        let mut tags = ETAGS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        match resp.etag {
            Some(new_tag) => {
                tags.insert(url.to_owned(), new_tag);
            }
            None => {
                tags.remove(url);
            }
        }
    }
    String::from_utf8(resp.body).map_err(|_| FetchError::NotText)
}

impl Http for CachedHttp {
    fn get(&self, url: &str) -> Result<String, FetchError> {
        let (flight_lock, flight_cv) =
            IN_FLIGHT.get_or_init(|| (Mutex::new(HashSet::new()), std::sync::Condvar::new()));
        let neg = NEGATIVE.get_or_init(|| Mutex::new(HashMap::new()));
        loop {
            if let Some(bytes) = get_fresh_arc(url) {
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    return Ok(text.to_owned());
                }
            }
            // Recently failed URL: serve stale if available, otherwise fail without a network hit.
            {
                let mut map = neg.lock().unwrap_or_else(|p| p.into_inner());
                if let Some((at, err)) = map.get(url).copied() {
                    if at.elapsed() < NEGATIVE_TTL {
                        if let Some(bytes) = get_stale_arc(url) {
                            if let Ok(text) = std::str::from_utf8(&bytes) {
                                note_stale_hit();
                                return Ok(text.to_owned());
                            }
                        }
                        return Err(err);
                    }
                    map.remove(url);
                }
            }
            let leader = {
                let mut set = flight_lock.lock().unwrap_or_else(|p| p.into_inner());
                if set.insert(url.to_owned()) {
                    true
                } else {
                    // Wait for the in-flight fetch of the same URL, then re-check caches.
                    while set.contains(url) {
                        set = flight_cv.wait(set).unwrap_or_else(|p| p.into_inner());
                    }
                    false
                }
            };
            if !leader {
                continue;
            }
            // Removes the URL from IN_FLIGHT and wakes waiters even if the fetch panics.
            let _flight_guard = FlightGuard(url.to_owned());
            let outcome = match conditional_text_fetch(url) {
                Ok(text) => {
                    note_network(url, text.len());
                    put(url, text.as_bytes());
                    Ok(text)
                }
                Err(err) => {
                    if let Some(bytes) = get_stale_arc(url) {
                        if let Ok(text) = std::str::from_utf8(&bytes) {
                            note_stale_hit();
                            Ok(text.to_owned())
                        } else {
                            Err(err)
                        }
                    } else {
                        if !matches!(err, FetchError::Status(404 | 410)) {
                            neg.lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .insert(url.to_owned(), (Instant::now(), err));
                        }
                        Err(err)
                    }
                }
            };
            return outcome;
        }
    }
}

/// Releases a single-flight claim on drop (normal return or panic), waking waiters.
struct FlightGuard(String);

impl Drop for FlightGuard {
    fn drop(&mut self) {
        if let Some((lock, cv)) = IN_FLIGHT.get() {
            let mut set = lock.lock().unwrap_or_else(|p| p.into_inner());
            set.remove(&self.0);
            cv.notify_all();
        }
    }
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
