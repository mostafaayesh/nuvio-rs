//! TorBox UI state and background workers.
//!
//! The screen thread never blocks on the network: actions set a model state, spawn a worker, and
//! bump `revision`; the host loop notices the revision, calls `Dispatcher::store_changed`, and the
//! screen invalidates its frame.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use nuvio_data::url::CINEMETA_BASE;
use nuvio_data::{
    fetch_catalog, fetch_meta, CatalogRequest, DeviceAuthPoll, DeviceAuthStart, Meta, MetaPreview,
    NetHttp, ProtocolError, TorBoxClient, TorBoxError, TorBoxUser, TorrentInfo,
};

const SIGN_IN_DEADLINE: Duration = Duration::from_secs(600);

/// An owned snapshot the screen draws from without holding the model lock.
pub struct PageSnapshot {
    pub status: Status,
    pub user: Option<TorBoxUser>,
    pub library: Vec<(String, Option<String>)>,
    pub note: Option<String>,
    pub error: Option<String>,
    pub labels: &'static [&'static str],
}

pub type Shared = Arc<Mutex<TorBoxModel>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    TorBox,
    Movies,
    Series,
    Detail,
}

impl Page {
    pub fn catalog_kind(self) -> Option<&'static str> {
        match self {
            Self::Movies => Some("movie"),
            Self::Series => Some("series"),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct CatalogState {
    pub kind: String,
    pub loading: bool,
    pub error: Option<String>,
    pub items: Vec<MetaPreview>,
}

#[derive(Default)]
pub struct DetailState {
    pub kind: String,
    pub id: String,
    pub meta: Option<Meta>,
    pub loading: bool,
    pub error: Option<String>,
    pub matches: Vec<TorrentInfo>,
    pub match_note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    SignedOut,
    Starting,
    Checking,
    Awaiting { start: DeviceAuthStart },
    SignedIn,
}

pub struct TorBoxModel {
    pub page: Page,
    pub status: Status,
    pub user: Option<TorBoxUser>,
    pub library: Vec<TorrentInfo>,
    pub note: Option<String>,
    pub error: Option<String>,
    pub selected: Option<u32>,
    pub revision: u64,
    pub catalog: CatalogState,
    pub detail: DetailState,
    nav_gen: u64,
    api_key: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl TorBoxModel {
    fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}

fn lock(shared: &Shared) -> MutexGuard<'_, TorBoxModel> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Build the shared model and start validating a saved key, if one exists.
pub fn new_shared() -> Shared {
    let saved = load_key();
    let page = if std::env::var_os("NUVIO_OPEN_TORBOX").is_some() {
        Page::TorBox
    } else {
        Page::Home
    };
    let mut model = TorBoxModel {
        page,
        status: Status::SignedOut,
        user: None,
        library: Vec::new(),
        note: None,
        error: None,
        selected: None,
        revision: 0,
        catalog: CatalogState::default(),
        detail: DetailState::default(),
        nav_gen: 0,
        api_key: None,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    if let Some(key) = saved {
        model.status = Status::Checking;
        model.note = Some("Checking your TorBox account…".into());
        model.api_key = Some(key.clone());
        let shared = Arc::new(Mutex::new(model));
        let cancel = lock(&shared).cancel.clone();
        spawn_validate(shared.clone(), key, cancel);
        shared
    } else {
        Arc::new(Mutex::new(model))
    }
}

pub fn action_labels(model: &TorBoxModel) -> &'static [&'static str] {
    match model.status {
        Status::SignedOut => &["Sign in with TorBox"],
        Status::Starting | Status::Checking | Status::Awaiting { .. } => &["Cancel"],
        Status::SignedIn => &["Refresh library", "Sign out"],
    }
}

pub fn catalog_row_count(model: &TorBoxModel) -> usize {
    model.catalog.items.len().clamp(1, 8)
}

pub fn detail_action_labels(model: &TorBoxModel) -> &'static [&'static str] {
    if model.detail.loading {
        &["Back"]
    } else {
        &["Find TorBox copies", "Back"]
    }
}

pub fn on_action(shared: &Shared, index: u32) {
    let (page, status, catalog_kind, catalog_id, meta_kind, meta_id) = {
        let model = lock(shared);
        (
            model.page,
            model.status.clone(),
            model.catalog.kind.clone(),
            model
                .catalog
                .items
                .get(index as usize)
                .map(|item| item.id.clone()),
            model.detail.kind.clone(),
            model.detail.id.clone(),
        )
    };
    match page {
        Page::Home => match index {
            0 => open_torbox(shared),
            1 => open_catalog(shared, "movie"),
            2 => open_catalog(shared, "series"),
            _ => {}
        },
        Page::TorBox => match status {
            Status::SignedOut => {
                if index == 0 {
                    start_sign_in(shared);
                }
            }
            Status::Starting | Status::Checking | Status::Awaiting { .. } => {
                if index == 0 {
                    cancel(shared);
                }
            }
            Status::SignedIn => match index {
                0 => refresh_library(shared),
                1 => sign_out(shared),
                _ => {}
            },
        },
        Page::Movies | Page::Series => {
            let kind = page.catalog_kind().unwrap_or("movie");
            let has_items = {
                let model = lock(shared);
                !model.catalog.items.is_empty()
            };
            if has_items {
                if let Some(id) = catalog_id {
                    if kind == catalog_kind {
                        open_detail(shared, kind, &id);
                    }
                }
            } else {
                back(shared);
            }
        }
        Page::Detail => {
            if model_detail_loading(shared) {
                back(shared);
            } else {
                match index {
                    0 => find_torbox_copies(shared, &meta_kind, &meta_id),
                    1 => {
                        back(shared);
                    }
                    _ => {}
                }
            }
        }
    }
}

fn model_detail_loading(shared: &Shared) -> bool {
    lock(shared).detail.loading
}

pub fn open_torbox(shared: &Shared) {
    let mut model = lock(shared);
    if model.page != Page::TorBox {
        model.nav_gen = model.nav_gen.wrapping_add(1);
        model.page = Page::TorBox;
        model.selected = None;
        model.bump();
    }
}

pub fn open_catalog(shared: &Shared, kind: &str) {
    let (page, gen) = {
        let mut model = lock(shared);
        model.nav_gen = model.nav_gen.wrapping_add(1);
        let gen = model.nav_gen;
        model.catalog = CatalogState {
            kind: kind.to_owned(),
            loading: true,
            error: None,
            items: Vec::new(),
        };
        model.page = if kind == "series" {
            Page::Series
        } else {
            Page::Movies
        };
        model.selected = None;
        model.bump();
        (model.page, gen)
    };
    let shared = shared.clone();
    let kind = kind.to_owned();
    thread::spawn(move || {
        let request = CatalogRequest::new(&kind, "top");
        let result = fetch_catalog(&NetHttp, CINEMETA_BASE, &request);
        let mut model = lock(&shared);
        if model.nav_gen != gen || model.page != page {
            return;
        }
        model.catalog.loading = false;
        match result {
            Ok(response) => {
                model.catalog.items = response.metas;
                model.catalog.error = None;
            }
            Err(error) => {
                model.catalog.items.clear();
                model.catalog.error = Some(describe_protocol(&error));
            }
        }
        model.bump();
    });
}

pub fn open_detail(shared: &Shared, kind: &str, id: &str) {
    let gen = {
        let mut model = lock(shared);
        model.nav_gen = model.nav_gen.wrapping_add(1);
        let gen = model.nav_gen;
        model.detail = DetailState {
            kind: kind.to_owned(),
            id: id.to_owned(),
            meta: None,
            loading: true,
            error: None,
            matches: Vec::new(),
            match_note: None,
        };
        model.page = Page::Detail;
        model.selected = None;
        model.bump();
        gen
    };
    let shared = shared.clone();
    let kind = kind.to_owned();
    let id = id.to_owned();
    thread::spawn(move || {
        let result = fetch_meta(&NetHttp, CINEMETA_BASE, &kind, &id);
        let mut model = lock(&shared);
        if model.nav_gen != gen || model.page != Page::Detail {
            return;
        }
        model.detail.loading = false;
        match result {
            Ok(meta) => {
                model.detail.meta = Some(meta);
                model.detail.error = None;
            }
            Err(error) => {
                model.detail.error = Some(describe_protocol(&error));
            }
        }
        model.bump();
    });
}

/// Match the detail title against TorBox library names (all significant title words must appear,
/// and the year when the metadata carries one). Purely local; no network.
pub fn find_torbox_copies(shared: &Shared, kind: &str, id: &str) {
    let mut model = lock(shared);
    if model.detail.kind != kind || model.detail.id != id {
        return;
    }
    if !matches!(model.status, Status::SignedIn) {
        model.detail.matches.clear();
        model.detail.match_note = Some("Sign in to TorBox first, then find copies.".into());
        model.bump();
        return;
    }
    let Some(meta) = model.detail.meta.as_ref() else {
        return;
    };
    let matches = match_library(&model.library, meta);
    model.detail.match_note = Some(if matches.is_empty() {
        "No matching torrents in your TorBox library.".into()
    } else {
        format!("{} matching TorBox torrent(s):", matches.len())
    });
    model.detail.matches = matches;
    model.bump();
}

fn match_library(library: &[TorrentInfo], meta: &Meta) -> Vec<TorrentInfo> {
    let words = significant_words(&meta.name);
    if words.is_empty() {
        return Vec::new();
    }
    let year = meta
        .release_info
        .as_deref()
        .or(meta.released.as_deref())
        .and_then(|value| value.get(0..4))
        .filter(|value| value.chars().all(|c| c.is_ascii_digit()));
    let filter = |require_year: bool| -> Vec<TorrentInfo> {
        library
            .iter()
            .filter(|item| {
                let Some(name) = item.name.as_deref() else {
                    return false;
                };
                let lower = name.to_ascii_lowercase();
                let words_ok = words.iter().all(|word| lower.contains(word));
                let year_ok = !require_year || year.is_none_or(|year| lower.contains(year));
                words_ok && year_ok
            })
            .cloned()
            .collect()
    };
    let mut matches = filter(true);
    if matches.is_empty() && year.is_some() {
        // Torrent names often omit the year; retry on the title words alone.
        matches = filter(false);
    }
    matches.truncate(4);
    matches
}

fn significant_words(title: &str) -> Vec<String> {
    const STOP: &[&str] = &["the", "a", "an", "of", "and", "or", "to", "in", "for"];
    title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .filter(|word| word.len() >= 2 && !STOP.contains(&word.as_str()))
        .collect()
}

fn describe_protocol(error: &ProtocolError) -> String {
    match error {
        ProtocolError::Fetch(nuvio_data::FetchError::TimedOut) => "Cinemeta timed out.".into(),
        ProtocolError::Fetch(nuvio_data::FetchError::Transport) => {
            "Could not reach Cinemeta.".into()
        }
        ProtocolError::Fetch(nuvio_data::FetchError::Status(status)) => {
            format!("Cinemeta returned HTTP {status}.")
        }
        ProtocolError::Fetch(_) => "Cinemeta answered with an unreadable response.".into(),
        ProtocolError::Parse(_) => "Cinemeta answered with invalid JSON.".into(),
        ProtocolError::NotFound => "Cinemeta has no entry for this title.".into(),
    }
}

pub fn back(shared: &Shared) -> bool {
    let mut model = lock(shared);
    match model.page {
        Page::Home => false,
        Page::Detail => {
            model.nav_gen = model.nav_gen.wrapping_add(1);
            model.page = if model.detail.kind == "series" {
                Page::Series
            } else {
                Page::Movies
            };
            model.selected = None;
            model.bump();
            true
        }
        Page::Movies | Page::Series => {
            model.nav_gen = model.nav_gen.wrapping_add(1);
            model.page = Page::Home;
            model.selected = None;
            model.bump();
            true
        }
        Page::TorBox => {
            model.cancel.store(true, Ordering::Relaxed);
            model.cancel = Arc::new(AtomicBool::new(false));
            model.page = Page::Home;
            model.selected = None;
            model.bump();
            true
        }
    }
}

pub fn start_sign_in(shared: &Shared) {
    let cancel = {
        let mut model = lock(shared);
        model.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        model.cancel = cancel.clone();
        model.status = Status::Starting;
        model.user = None;
        model.library.clear();
        model.note = Some("Starting TorBox sign-in…".into());
        model.error = None;
        model.api_key = None;
        model.bump();
        cancel
    };
    let shared = shared.clone();
    thread::spawn(move || run_sign_in(shared, cancel));
}

fn run_sign_in(shared: Shared, cancel: Arc<AtomicBool>) {
    let client = TorBoxClient::net(None);
    let start = match client.start_device_auth("Nuvio") {
        Ok(start) => start,
        Err(error) => {
            finish_error(
                &shared,
                &cancel,
                format!("Could not start TorBox sign-in: {}", describe(&error)),
            );
            return;
        }
    };
    {
        let mut model = lock(&shared);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        model.status = Status::Awaiting {
            start: start.clone(),
        };
        model.note = Some("Waiting for you to authorize this TV…".into());
        model.bump();
    }

    let deadline = Instant::now() + SIGN_IN_DEADLINE;
    let mut interval = start.interval_seconds.clamp(1, 15);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if Instant::now() >= deadline {
            finish_error(
                &shared,
                &cancel,
                "TorBox sign-in timed out. Start again.".into(),
            );
            return;
        }
        if !sleep_cancellable(Duration::from_secs(interval), &cancel) {
            return;
        }
        match client.poll_device_auth(&start.device_code) {
            Ok(DeviceAuthPoll::Authorized { access_token }) => {
                finish_authorized(&shared, &cancel, &access_token);
                return;
            }
            Ok(DeviceAuthPoll::Pending) => {}
            Ok(DeviceAuthPoll::SlowDown { interval_seconds }) => {
                interval = interval_seconds.unwrap_or(interval + 5).clamp(1, 30);
            }
            Ok(DeviceAuthPoll::Expired) => {
                finish_error(&shared, &cancel, "TorBox code expired. Start again.".into());
                return;
            }
            Ok(DeviceAuthPoll::Denied) => {
                finish_error(&shared, &cancel, "TorBox sign-in was denied.".into());
                return;
            }
            Ok(DeviceAuthPoll::Failed { message }) => {
                let message = message.unwrap_or_else(|| "TorBox sign-in failed.".into());
                finish_error(&shared, &cancel, message);
                return;
            }
            Err(_) => {
                // A poll that never reached TorBox says nothing about the code; keep the code
                // visible and retry until the deadline.
            }
        }
    }
}

fn finish_authorized(shared: &Shared, cancel: &AtomicBool, access_token: &str) {
    let client = TorBoxClient::net(Some(access_token));
    let user = match client.me() {
        Ok(user) => user,
        Err(error) => {
            finish_error(
                shared,
                cancel,
                format!("TorBox sign-in failed: {}", describe(&error)),
            );
            return;
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let saved = save_key(access_token);
    let library_result = client.list_torrents();
    let mut model = lock(shared);
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    model.api_key = Some(access_token.to_owned());
    model.user = Some(user);
    model.status = Status::SignedIn;
    model.note = None;
    model.error = if saved {
        None
    } else {
        Some("Signed in, but the key could not be saved on this TV.".into())
    };
    apply_library(&mut model, library_result);
    model.bump();
}

fn finish_error(shared: &Shared, cancel: &AtomicBool, message: String) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let mut model = lock(shared);
    model.status = Status::SignedOut;
    model.note = None;
    model.error = Some(message);
    model.user = None;
    model.library.clear();
    model.bump();
}

fn spawn_validate(shared: Shared, key: String, cancel: Arc<AtomicBool>) {
    thread::spawn(move || {
        let client = TorBoxClient::net(Some(&key));
        let user = match client.me() {
            Ok(user) => user,
            Err(error) => {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let rejected = matches!(
                    error,
                    TorBoxError::Api {
                        status: 401 | 403,
                        ..
                    }
                );
                if rejected {
                    remove_key();
                }
                let mut model = lock(&shared);
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                model.status = Status::SignedOut;
                model.note = None;
                model.api_key = None;
                model.error = Some(if rejected {
                    "TorBox rejected the saved key. Sign in again.".into()
                } else {
                    format!("Could not check the saved TorBox key: {}", describe(&error))
                });
                model.bump();
                return;
            }
        };
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let library_result = client.list_torrents();
        let mut model = lock(&shared);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        model.user = Some(user);
        model.status = Status::SignedIn;
        model.note = None;
        model.error = None;
        apply_library(&mut model, library_result);
        model.bump();
    });
}

pub fn refresh_library(shared: &Shared) {
    let (key, cancel) = {
        let mut model = lock(shared);
        model.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        model.cancel = cancel.clone();
        let Some(key) = model.api_key.clone() else {
            return;
        };
        model.note = Some("Refreshing TorBox library…".into());
        model.error = None;
        model.bump();
        (key, cancel)
    };
    let shared = shared.clone();
    thread::spawn(move || {
        let client = TorBoxClient::net(Some(&key));
        let result = client.list_torrents();
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let mut model = lock(&shared);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        model.note = None;
        apply_library(&mut model, result);
        model.bump();
    });
}

pub fn sign_out(shared: &Shared) {
    remove_key();
    let mut model = lock(shared);
    model.cancel.store(true, Ordering::Relaxed);
    model.cancel = Arc::new(AtomicBool::new(false));
    model.status = Status::SignedOut;
    model.api_key = None;
    model.user = None;
    model.library.clear();
    model.note = None;
    model.error = None;
    model.bump();
}

pub fn cancel(shared: &Shared) {
    let mut model = lock(shared);
    model.cancel.store(true, Ordering::Relaxed);
    model.cancel = Arc::new(AtomicBool::new(false));
    if !matches!(model.status, Status::SignedIn | Status::SignedOut) {
        model.status = Status::SignedOut;
        model.api_key = None;
        model.user = None;
        model.library.clear();
        model.note = None;
        model.error = None;
        model.bump();
    }
}

fn apply_library(model: &mut TorBoxModel, result: Result<Vec<TorrentInfo>, TorBoxError>) {
    match result {
        Ok(items) => {
            model.library = items;
            model.error = None;
        }
        Err(error) => {
            model.library.clear();
            model.error = Some(format!(
                "Could not load TorBox library: {}",
                describe(&error)
            ));
        }
    }
}

fn sleep_cancellable(total: Duration, cancel: &AtomicBool) -> bool {
    let until = Instant::now() + total;
    while Instant::now() < until {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let remaining = until.saturating_duration_since(Instant::now());
        thread::sleep(remaining.min(Duration::from_millis(200)));
    }
    !cancel.load(Ordering::Relaxed)
}

pub fn describe(error: &TorBoxError) -> String {
    match error {
        TorBoxError::Transport(nuvio_data::FetchError::TimedOut) => "TorBox timed out.".into(),
        TorBoxError::Transport(_) => "Could not reach TorBox.".into(),
        TorBoxError::Http { status, .. } => format!("TorBox returned HTTP {status}."),
        TorBoxError::Api {
            status,
            error,
            detail,
        } => {
            if let Some(detail) = detail {
                detail.clone()
            } else if let Some(code) = error {
                format!("TorBox error {code} (HTTP {status}).")
            } else {
                format!("TorBox error (HTTP {status}).")
            }
        }
        TorBoxError::MissingApiKey => "No TorBox API key is stored.".into(),
        TorBoxError::Parse(_) => "TorBox answered with an unexpected response.".into(),
    }
}

pub fn plan_name(plan: Option<i64>) -> &'static str {
    match plan {
        Some(0) => "Free",
        Some(1) => "Essential",
        Some(2) => "Pro",
        Some(3) => "Standard",
        _ => "TorBox",
    }
}

// ---------------------------------------------------------------------------------------------
// key persistence
// ---------------------------------------------------------------------------------------------

fn key_candidates() -> Vec<PathBuf> {
    if let Some(path) = std::env::var_os("NUVIO_TORBOX_KEY_FILE") {
        if !path.is_empty() {
            return vec![PathBuf::from(path)];
        }
    }
    let id = nuvio_base::paths::app_id();
    let mut paths = Vec::new();
    if cfg!(feature = "wayland") {
        paths.push(PathBuf::from(format!("/media/developer/{id}-torbox.key")));
        paths.push(PathBuf::from(format!("/media/internal/.{id}-torbox.key")));
    }
    paths.push(nuvio_base::paths::runtime_dir().join("torbox.key"));
    paths.push(nuvio_base::paths::in_app_dir("torbox.key"));
    paths
}

fn load_key() -> Option<String> {
    // An explicit API key for development / TV provisioning wins over saved device-auth keys.
    if let Some(key) = std::env::var_os("NUVIO_TORBOX_API_KEY") {
        let key = key.to_string_lossy();
        let key = key.trim();
        if !key.is_empty() {
            return Some(key.to_owned());
        }
    }
    for path in key_candidates() {
        if let Ok(text) = fs::read_to_string(&path) {
            let text = text.trim();
            if !text.is_empty() {
                return Some(text.to_owned());
            }
        }
    }
    None
}

fn save_key(key: &str) -> bool {
    use std::io::Write;
    for path in key_candidates() {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if let Ok(mut file) = options.open(&path) {
            if file.write_all(key.as_bytes()).is_ok() && file.write_all(b"\n").is_ok() {
                return true;
            }
        }
    }
    false
}

fn remove_key() {
    for path in key_candidates() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_names_match_the_api_docs() {
        assert_eq!(plan_name(Some(0)), "Free");
        assert_eq!(plan_name(Some(1)), "Essential");
        assert_eq!(plan_name(Some(2)), "Pro");
        assert_eq!(plan_name(Some(3)), "Standard");
        assert_eq!(plan_name(None), "TorBox");
    }

    #[test]
    fn significant_words_drop_short_and_stop_words() {
        assert_eq!(
            significant_words("The Lord of the Rings"),
            ["lord", "rings"]
        );
        assert!(significant_words("a an of and or to in for").is_empty());
    }

    fn meta(name: &str, release_info: Option<&str>) -> Meta {
        Meta {
            id: "tt1".into(),
            kind: "movie".into(),
            name: name.into(),
            poster: None,
            poster_shape: nuvio_data::PosterShape::Poster,
            background: None,
            logo: None,
            description: None,
            release_info: release_info.map(str::to_owned),
            released: None,
            runtime: None,
            imdb_rating: None,
            genres: Vec::new(),
            director: Vec::new(),
            cast: Vec::new(),
            videos: Vec::new(),
        }
    }

    fn library(names: &[&str]) -> Vec<TorrentInfo> {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| TorrentInfo {
                id: Some(i as u64 + 1),
                name: Some((*name).to_owned()),
                ..TorrentInfo::default()
            })
            .collect()
    }

    #[test]
    fn match_library_requires_every_title_word_and_prefers_matching_year() {
        let lib = library(&[
            "The.Shawshank.Redemption.1994.1080p",
            "The.Shawshank.Redemption.2001.2160p",
            "Shawshank.Redemption.1994.720p",
        ]);
        let matches = match_library(&lib, &meta("The Shawshank Redemption", Some("1994")));
        assert_eq!(matches.len(), 2);
        assert_eq!(
            matches[0].name.as_deref(),
            Some("The.Shawshank.Redemption.1994.1080p")
        );
        assert_eq!(
            matches[1].name.as_deref(),
            Some("Shawshank.Redemption.1994.720p")
        );
    }

    #[test]
    fn match_library_falls_back_to_title_words_when_year_is_absent() {
        let lib = library(&["Big.Buck.Bunny.2160p.HDR", "Totally.Other.Movie.2008"]);
        let matches = match_library(&lib, &meta("Big Buck Bunny", Some("2008")));
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].name.as_deref(), Some("Big.Buck.Bunny.2160p.HDR"));
    }

    #[test]
    fn error_descriptions_never_include_a_url_or_key() {
        let described = describe(&TorBoxError::Api {
            status: 409,
            error: Some("NOT_CACHED".into()),
            detail: Some("Torrent is not cached".into()),
        });
        assert_eq!(described, "Torrent is not cached");
        assert!(
            !describe(&TorBoxError::Transport(nuvio_data::FetchError::Transport)).contains("http")
        );
    }
}
