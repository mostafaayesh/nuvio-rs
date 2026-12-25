//! TorBox UI state and background workers.
//!
//! The screen thread never blocks on the network: actions set a model state, spawn a worker, and
//! bump `revision`; the host loop notices the revision, calls `Dispatcher::store_changed`, and the
//! screen invalidates its frame.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use nuvio_data::url::CINEMETA_BASE;
use nuvio_data::{
    fetch_catalog, fetch_meta, fetch_streams, CatalogRequest, DeviceAuthPoll, DeviceAuthStart,
    DownloadItem, Meta, MetaPreview, ProtocolError, Stream, TorBoxClient, TorBoxError, TorBoxUser,
    TorrentFile,
};

const SIGN_IN_DEADLINE: Duration = Duration::from_secs(600);

pub type Shared = Arc<Mutex<TorBoxModel>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    TorBox,
    Library,
    Search,
    #[allow(dead_code)]
    SearchResults,
    Movies,
    Series,
    Detail,
    Settings,
}

pub struct LibraryView {
    pub title: String,
    pub query: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    /// Shared with `TorBoxModel::library` for the unfiltered view, so the list is stored once.
    pub items: Arc<Vec<DownloadItem>>,
}

impl Default for LibraryView {
    fn default() -> Self {
        Self {
            title: "TorBox library".into(),
            query: None,
            loading: false,
            error: None,
            items: Arc::new(Vec::new()),
        }
    }
}

pub struct PlayRequest {
    url: String,
    now_playing: NowPlaying,
}

/// Title context passed into the player once and shown on the playback overlay.
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
#[derive(Clone, Debug, Default)]
pub struct NowPlaying {
    pub title: String,
    pub facts: String,
    pub duration_ms: Option<i64>,
    pub hdr: bool,
    pub tint: [f32; 4],
    /// Resume position applied once the media reports ready (from play history).
    pub start_position_ms: Option<i64>,
    /// Dolby Vision profile to declare on the URI Load (`None` = no Dolby Vision source).
    pub dv_profile: Option<i64>,
}

/// How far a finished playback session reached; feeds play-history progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayProgress {
    pub position_ms: Option<i64>,
}

impl PlayRequest {
    #[allow(dead_code)]
    pub fn into_url(self) -> String {
        self.url
    }

    #[cfg_attr(not(feature = "wayland"), allow(dead_code))]
    pub fn into_parts(self) -> (String, NowPlaying) {
        (self.url, self.now_playing)
    }
}

fn make_play_request(model: &mut TorBoxModel, url: String, stream: Option<&Stream>) -> PlayRequest {
    let mut info = now_playing_for(model, stream);
    if let Some(meta_id) = model.detail.meta.as_ref().map(|m| m.id.clone()) {
        let episode = (model.detail.kind == "series")
            .then(|| model.detail.stream_title.clone())
            .flatten();
        info.start_position_ms = crate::history::resume_for(&meta_id, episode.as_deref());
    }
    let key = crate::history::record_start(model, &info, stream);
    if let Some(key) = key {
        model.history_items = crate::history::recent_previews();
        model.active_history_key = Some(key);
    }
    PlayRequest {
        url,
        now_playing: info,
    }
}

/// Build the player's now-playing context from the current Detail state. Never includes a
/// filename, URL or service message: only the catalog title, readable source facts and runtime.
pub fn now_playing_for(model: &TorBoxModel, stream: Option<&Stream>) -> NowPlaying {
    let meta = model.detail.meta.as_ref();
    let facts = stream.map(stream_facts);
    let is_series = model.detail.kind == "series";
    let title = match (meta, model.detail.stream_title.as_deref()) {
        (Some(meta), Some(label)) if is_series => format!("{} · {}", label, meta.name),
        (Some(meta), _) => meta.name.clone(),
        (None, Some(label)) => label.to_owned(),
        (None, None) => String::new(),
    };
    let mut parts: Vec<String> = Vec::new();
    if !is_series {
        if let Some(year) = meta.and_then(|m| {
            m.release_info
                .as_deref()
                .or(m.released.as_deref())
                .map(str::trim)
                .filter(|value| !value.is_empty())
        }) {
            parts.push(year.chars().take(4).collect());
        }
    }
    if let Some(facts) = &facts {
        for value in [&facts.resolution, &facts.hdr, &facts.audio, &facts.size] {
            if !value.is_empty() {
                parts.push(value.clone());
            }
        }
    }
    let hdr = facts.as_ref().is_some_and(|f| {
        f.hdr.to_ascii_lowercase().contains("hdr") || f.hdr.to_ascii_lowercase().contains("dolby")
    });
    let duration_ms = if is_series {
        None
    } else {
        meta.and_then(|m| m.runtime.as_deref())
            .and_then(parse_runtime_ms)
    };
    NowPlaying {
        title,
        facts: parts.join(" · "),
        duration_ms,
        hdr,
        tint: crate::lamplight::current_tint(),
        start_position_ms: None,
        dv_profile: facts.as_ref().and_then(|f| f.dv_profile),
    }
}

fn parse_runtime_ms(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let mut minutes = 0i64;
    let mut number = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_digit() {
            number.push(ch);
        } else if !number.is_empty() {
            let value: i64 = number.parse().ok()?;
            number.clear();
            if ch == 'h' {
                minutes += value * 60;
            } else if ch == 'm' {
                minutes += value;
            } else if ch == ' ' {
                // unit follows
            }
        }
    }
    if !number.is_empty() {
        // Bare number in a string like "142 min" / "167"
        let value: i64 = number.parse().ok()?;
        if minutes == 0 {
            minutes = value;
        }
    }
    (minutes > 0).then_some(minutes * 60_000)
}

pub const SEARCH_TILES: [&str; 39] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S",
    "T", "U", "V", "W", "X", "Y", "Z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "Space",
    "Del", "Clear",
];
pub const SEARCH_LIBRARY_VISIBLE: usize = 7;

/// Grid position (row, column) of a keyboard tile in the 10-column D-pad grid. Rows 0-2 hold ten
/// tiles each; the bottom row is 4-9, Space (spanning columns 6-7), Del (8) and Clear (9).
pub fn search_tile_pos(index: usize) -> (usize, usize) {
    if index <= 35 {
        (index / 10, index % 10)
    } else {
        match index {
            36 => (3, 6),
            37 => (3, 8),
            _ => (3, 9),
        }
    }
}

pub fn search_tile_index(row: usize, col: usize) -> Option<usize> {
    match row {
        0..=2 if col < 10 => Some(row * 10 + col),
        3 => match col {
            0..=5 => Some(30 + col),
            6 | 7 => Some(36),
            8 => Some(37),
            9 => Some(38),
            _ => None,
        },
        _ => None,
    }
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
    pub meta: Option<Meta>,
    pub loading: bool,
    pub error: Option<String>,
    pub streams: Vec<Stream>,
    pub stream_loading: bool,
    pub stream_error: Option<String>,
    pub stream_title: Option<String>,
    /// Which episode/title the current sources belong to (the stream lookup id).
    pub stream_video_id: Option<String>,
    /// Monotonic token so stale in-flight stream lookups are discarded (episode switches).
    pub stream_token: u64,
    /// Start the first playable stream as soon as the in-flight lookup lands (Play pressed
    /// while sources were still loading).
    pub auto_play: bool,
}

#[derive(Default)]
pub struct HomeState {
    pub loading: bool,
    pub error: Option<String>,
    pub items: Vec<MetaPreview>,
    pub series: Vec<MetaPreview>,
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
    pub library: Arc<Vec<DownloadItem>>,
    pub library_view: LibraryView,
    pub search_query: String,
    /// Composing text from the webOS on-screen keyboard (shown after the committed query).
    pub search_preedit: String,
    /// True while the query is being edited with a physical/OSK keyboard (not the D-pad grid):
    /// arrows and OK then navigate the result strip instead of the hidden/background grid.
    pub search_text_mode: bool,
    pub search_error: Option<String>,
    pub search_loading: bool,
    pub stream_note: Option<String>,
    pub stream_error: Option<String>,
    play_request: Option<PlayRequest>,
    pub note: Option<String>,
    pub error: Option<String>,
    pub selected: Option<u32>,
    pub revision: u64,
    pub catalog: CatalogState,
    pub detail: DetailState,
    pub home: HomeState,
    pub search_results: Vec<MetaPreview>,
    /// Recently played cards (Home's third row) mirrored from `history::recent_previews`.
    pub history_items: Vec<MetaPreview>,
    /// Key of the history entry belonging to the active playback request.
    active_history_key: Option<String>,
    /// Synopses fetched for search results while the open card rests on them.
    pub search_synopses: HashMap<String, String>,
    search_synopsis_pending: HashSet<String>,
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
    } else if std::env::var_os("NUVIO_OPEN_SEARCH").is_some() {
        Page::Search
    } else {
        Page::Home
    };
    let mut model = TorBoxModel {
        page,
        status: Status::SignedOut,
        user: None,
        library: Arc::new(Vec::new()),
        library_view: LibraryView::default(),
        search_query: String::new(),
        search_preedit: String::new(),
        search_text_mode: false,
        search_error: None,
        search_loading: false,
        stream_note: None,
        stream_error: None,
        play_request: None,
        note: None,
        error: None,
        selected: None,
        revision: 0,
        catalog: CatalogState::default(),
        detail: DetailState::default(),
        home: HomeState::default(),
        search_results: Vec::new(),
        history_items: crate::history::recent_previews(),
        active_history_key: None,
        search_synopses: HashMap::new(),
        search_synopsis_pending: HashSet::new(),
        nav_gen: 0,
        api_key: None,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let shared = if let Some(key) = saved {
        model.status = Status::Checking;
        model.note = Some("Checking your TorBox account…".into());
        model.api_key = Some(key.clone());
        let shared = Arc::new(Mutex::new(model));
        let cancel = lock(&shared).cancel.clone();
        spawn_validate(shared.clone(), key, cancel);
        shared
    } else {
        Arc::new(Mutex::new(model))
    };
    load_home(&shared);
    shared
}

/// Let a background artwork worker wake the screen: a model revision is all the loop needs.
pub fn notify_changed(shared: &Shared) {
    lock(shared).bump();
}

/// Load the Home discovery strip from Cinemeta (13 popular movies). TorBox is never the source
/// of Home content: it is only a provider underneath a title's detail page.
pub fn load_home(shared: &Shared) {
    {
        let mut model = lock(shared);
        model.home.loading = true;
        model.home.error = None;
        model.bump();
    }
    let shared = shared.clone();
    thread::spawn(move || {
        let movies = fetch_catalog(
            &crate::cache::CachedHttp,
            CINEMETA_BASE,
            &CatalogRequest::new("movie", "top"),
        );
        let series = fetch_catalog(
            &crate::cache::CachedHttp,
            CINEMETA_BASE,
            &CatalogRequest::new("series", "top"),
        );
        let mut model = lock(&shared);
        model.home.loading = false;
        let mut movies_items = Vec::new();
        let mut series_items = Vec::new();
        let mut last_error = None;
        match movies {
            Ok(response) => movies_items.extend(response.metas.into_iter().take(13)),
            Err(error) => last_error = Some(error),
        }
        match series {
            Ok(response) => series_items.extend(response.metas.into_iter().take(13)),
            Err(error) => {
                if last_error.is_none() {
                    last_error = Some(error);
                }
            }
        }
        if movies_items.is_empty() && series_items.is_empty() {
            if let Some(error) = last_error {
                model.home.error = Some(describe_protocol(&error));
            }
        } else {
            model.home.error = None;
            model.home.items = movies_items;
            model.home.series = series_items;
            let mut queued = model.home.items.clone();
            queued.extend(model.home.series.iter().cloned());
            let prefetch: Vec<(String, String)> = model
                .home
                .items
                .iter()
                .chain(model.home.series.iter())
                .take(10)
                .map(|item| (item.kind.clone(), item.id.clone()))
                .collect();
            model.bump();
            drop(model);
            crate::cache::prefetch_meta_batch(prefetch);
            crate::lamplight::queue_posters(shared.clone(), queued);
            return;
        }
        model.bump();
    });
}

pub fn action_labels(model: &TorBoxModel) -> &'static [&'static str] {
    match model.status {
        Status::SignedOut => &["Sign in with TorBox"],
        Status::Starting | Status::Checking | Status::Awaiting { .. } => &["Cancel"],
        Status::SignedIn => &["Open library", "Refresh library", "Sign out"],
    }
}

pub fn settings_labels(model: &TorBoxModel) -> &'static [&'static str] {
    match model.status {
        Status::SignedIn => &[
            "TorBox account & downloads",
            "Refresh TorBox library",
            "Sign out of TorBox",
            "Clear play history",
        ],
        _ => &["Connect TorBox account", "Clear play history"],
    }
}

pub fn search_results_row_count(model: &TorBoxModel) -> usize {
    model.search_results.len().max(1)
}

pub fn catalog_row_count(model: &TorBoxModel) -> usize {
    model.catalog.items.len().max(1)
}

fn stream_text(value: &str) -> String {
    value
        .chars()
        .filter(|ch| {
            ch.is_alphanumeric()
                || matches!(
                    ch,
                    ' ' | '.'
                        | '-'
                        | '_'
                        | ':'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '/'
                        | '+'
                        | '&'
                        | ','
                        | '\''
                        | '·'
                )
        })
        .collect::<String>()
}

pub fn stream_label(index: usize, stream: &Stream) -> String {
    let source = stream_text(stream.name.as_deref().unwrap_or("Stream"));
    let file = stream
        .behavior_hints
        .filename
        .as_deref()
        .or(stream.title.as_deref())
        .unwrap_or("");
    let file = file.lines().next().unwrap_or("").trim();
    let file = stream_text(file);
    let label = if file.trim().is_empty() {
        format!("{}. {}", index + 1, source.trim())
    } else {
        format!("{}. {} · {}", index + 1, source.trim(), file.trim())
    };
    truncate_text(label.trim(), 64)
}

pub fn detail_labels(model: &TorBoxModel) -> Vec<String> {
    if model.detail.loading {
        return vec!["Back".into()];
    }
    if model.detail.stream_loading {
        return vec!["Finding streams…".into(), "Back".into()];
    }
    if let Some(error) = model.detail.stream_error.as_deref() {
        let _ = error;
        return vec!["Retry streams".into(), "Back".into()];
    }
    if model.detail.streams.is_empty() {
        return vec!["Find streams".into(), "Back".into()];
    }
    let mut labels = model
        .detail
        .streams
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, stream)| stream_label(i, stream))
        .collect::<Vec<_>>();
    labels.push("Back".into());
    labels
}

pub fn library_row_count(model: &TorBoxModel) -> usize {
    let view = &model.library_view;
    if view.loading || view.error.is_some() || view.items.is_empty() {
        1
    } else {
        view.items.len()
    }
}

fn truncate_text(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_owned()
    } else {
        let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn on_action(shared: &Shared, index: u32) {
    let (
        page,
        status,
        catalog_kind,
        catalog_id,
        search_pick,
        home_featured,
        streams_len,
        label_count,
    ) = {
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
            model
                .search_results
                .get(index as usize)
                .map(|item| (item.kind.clone(), item.id.clone())),
            model
                .home
                .items
                .first()
                .map(|item| (item.kind.clone(), item.id.clone())),
            model.detail.streams.len().min(6),
            detail_labels(&model).len(),
        )
    };
    match page {
        Page::Home => match index {
            0 | 1 => {
                if let Some((kind, id)) = home_featured {
                    open_detail(shared, &kind, &id);
                }
            }
            3 => open_catalog(shared, "movie"),
            4 => open_catalog(shared, "series"),
            5 => open_search(shared),
            6 => open_settings(shared),
            _ => {}
        },
        Page::Settings => {
            let clear_index = {
                let model = lock(shared);
                settings_labels(&model).len() as u32 - 1
            };
            if index == clear_index {
                crate::history::clear();
                let mut model = lock(shared);
                model.history_items = crate::history::recent_previews();
                model.bump();
                return;
            }
            match status {
                Status::SignedIn => match index {
                    0 => open_torbox(shared),
                    1 => refresh_library(shared),
                    2 => sign_out(shared),
                    _ => {}
                },
                _ => {
                    if index == 0 {
                        connect_torbox(shared);
                    }
                }
            }
        }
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
                0 => open_library(shared),
                1 => refresh_library(shared),
                2 => sign_out(shared),
                _ => {}
            },
        },
        Page::Library => {
            let (item, signed_in) = {
                let model = lock(shared);
                (
                    model.library_view.items.get(index as usize).cloned(),
                    model.status == Status::SignedIn,
                )
            };
            if let Some(item) = item {
                play_item(shared, &item);
            } else if !signed_in {
                connect_torbox(shared);
            }
        }
        Page::Search => search_key(shared, index as usize),
        Page::SearchResults => {
            if let Some((kind, id)) = search_pick {
                open_detail(shared, &kind, &id);
            } else {
                back(shared);
            }
        }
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
                return;
            }
            let stream_loading = {
                let model = lock(shared);
                model.detail.stream_loading
            };
            if stream_loading {
                back(shared);
                return;
            }
            if streams_len == 0 {
                match index {
                    0 => start_stream_lookup(shared),
                    1 => {
                        back(shared);
                    }
                    _ => {}
                }
                return;
            }
            if (index as usize) < streams_len {
                play_stream(shared, index as usize);
            } else if index as usize + 1 == label_count {
                back(shared);
            }
        }
    }
}

fn model_detail_loading(shared: &Shared) -> bool {
    lock(shared).detail.loading
}

/// Open the TorBox page and start device sign-in only when no sign-in is already in progress;
/// reopening an awaiting page keeps the same code instead of requesting a new one.
pub fn connect_torbox(shared: &Shared) {
    let needs_start = {
        let model = lock(shared);
        model.status == Status::SignedOut
    };
    open_torbox(shared);
    if needs_start {
        start_sign_in(shared);
    }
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

pub fn open_settings(shared: &Shared) {
    let mut model = lock(shared);
    model.nav_gen = model.nav_gen.wrapping_add(1);
    model.page = Page::Settings;
    model.selected = None;
    model.bump();
}

pub fn open_home(shared: &Shared) {
    let mut model = lock(shared);
    if model.page != Page::Home {
        model.nav_gen = model.nav_gen.wrapping_add(1);
        model.page = Page::Home;
        model.selected = None;
        model.bump();
    }
}

pub fn open_library(shared: &Shared) {
    let mut model = lock(shared);
    model.nav_gen = model.nav_gen.wrapping_add(1);
    model.library_view = LibraryView {
        title: "TorBox library".into(),
        query: None,
        loading: false,
        error: None,
        items: model.library.clone(),
    };
    model.page = Page::Library;
    model.selected = None;
    model.stream_note = None;
    model.stream_error = None;
    model.bump();
}

pub fn open_search(shared: &Shared) {
    let mut model = lock(shared);
    model.nav_gen = model.nav_gen.wrapping_add(1);
    model.page = Page::Search;
    model.search_query.clear();
    model.search_preedit.clear();
    model.search_results.clear();
    model.search_error = None;
    model.search_loading = false;
    model.search_text_mode = false;
    model.search_synopsis_pending.clear();
    model.selected = None;
    model.bump();
}

/// Return to Search from an opened title without losing the query, results, or live search.
pub fn resume_search(shared: &Shared) {
    let mut model = lock(shared);
    model.nav_gen = model.nav_gen.wrapping_add(1);
    model.page = Page::Search;
    model.search_loading = false;
    model.search_text_mode = false;
    model.selected = None;
    model.bump();
}

/// Fetch the synopsis of a search result for the open card (cached; one request in flight).
pub fn request_synopsis(shared: &Shared, kind: &str, id: &str) {
    {
        let mut model = lock(shared);
        if model.search_synopses.contains_key(id) || model.search_synopsis_pending.contains(id) {
            return;
        }
        model.search_synopsis_pending.insert(id.to_owned());
    }
    let shared = shared.clone();
    let kind = kind.to_owned();
    let id = id.to_owned();
    thread::spawn(move || {
        let result = fetch_meta(&crate::cache::CachedHttp, CINEMETA_BASE, &kind, &id);
        let mut model = lock(&shared);
        model.search_synopsis_pending.remove(&id);
        if let Ok(meta) = result {
            if let Some(description) = meta.description.filter(|text| !text.is_empty()) {
                model.search_synopses.insert(id, description);
                model.bump();
            }
        }
    });
}

/// Whether the Wayland build created a webOS `text_model` on-screen keyboard. When false (or on
/// the simulator) Search falls back to its D-pad grid.
static OSK_AVAILABLE: AtomicBool = AtomicBool::new(false);

#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn set_osk_available(available: bool) {
    OSK_AVAILABLE.store(available, Ordering::Relaxed);
}

pub fn osk_available() -> bool {
    OSK_AVAILABLE.load(Ordering::Relaxed)
}

/// Whether the webOS compositor keyboard panel is currently shown (TV only). The search UI
/// hides result artwork while it is up so the keyboard never overlaps content.
static OSK_PANEL_SHOWN: AtomicBool = AtomicBool::new(false);

#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn set_osk_panel_shown(shared: &Shared, shown: bool) {
    let changed = OSK_PANEL_SHOWN.swap(shown, Ordering::Relaxed) != shown;
    if changed {
        notify_changed(shared);
    }
}

pub fn osk_panel_shown() -> bool {
    OSK_PANEL_SHOWN.load(Ordering::Relaxed)
}

/// Show/update composing text from the OSK.
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn set_search_preedit(shared: &Shared, text: String) {
    let mut model = lock(shared);
    if model.search_preedit != text {
        model.search_preedit = text;
        model.bump();
    }
}

/// Append committed text from the desktop simulator's physical keyboard to the query.
#[cfg_attr(feature = "wayland", allow(dead_code))]
pub fn type_text(shared: &Shared, text: &str) {
    append_text(shared, text, false);
}

/// Append committed text from the webOS on-screen keyboard (TV); this enters text mode where
/// the D-pad moves straight to the result strip (the on-screen letter grid is hidden).
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn osk_type_text(shared: &Shared, text: &str) {
    append_text(shared, text, true);
}

/// Leave text mode when a result is chosen from the strip.
pub fn clear_text_mode(shared: &Shared) {
    let mut model = lock(shared);
    if model.search_text_mode {
        model.search_text_mode = false;
        model.bump();
    }
}

fn append_text(shared: &Shared, text: &str, via_osk: bool) {
    let mut model = lock(shared);
    for ch in text.chars() {
        if model.search_query.chars().count() >= 80 {
            break;
        }
        if ch == '\n' || ch == '\r' {
            break;
        }
        model.search_query.push(ch);
    }
    model.search_error = None;
    model.search_preedit.clear();
    model.search_text_mode = via_osk;
    model.bump();
    drop(model);
    schedule_search(shared, 260);
}

/// Delete the last character of the search query (OSK backspace).
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn backspace_text(shared: &Shared) {
    let mut model = lock(shared);
    let changed = model.search_query.pop().is_some();
    if changed {
        model.search_error = None;
        model.bump();
    }
    drop(model);
    if changed {
        schedule_search(shared, 260);
    }
}

/// Debounced live Cinemeta search for the Search page (movie + series, current query only).
fn schedule_search(shared: &Shared, debounce_ms: u64) {
    let (query, gen) = {
        let mut model = lock(shared);
        model.nav_gen = model.nav_gen.wrapping_add(1);
        let gen = model.nav_gen;
        let query = model.search_query.trim().to_owned();
        if query.is_empty() {
            model.search_loading = false;
            model.search_results.clear();
            model.search_error = None;
        } else {
            model.search_loading = true;
            model.search_error = None;
        }
        model.bump();
        (query, gen)
    };
    if query.is_empty() {
        return;
    }
    let shared = shared.clone();
    thread::spawn(move || {
        if debounce_ms > 0 {
            thread::sleep(Duration::from_millis(debounce_ms));
        }
        let movie_res = fetch_catalog(
            &crate::cache::CachedHttp,
            CINEMETA_BASE,
            &CatalogRequest::new("movie", "top").with_extra("search", &query),
        );
        let series_res = fetch_catalog(
            &crate::cache::CachedHttp,
            CINEMETA_BASE,
            &CatalogRequest::new("series", "top").with_extra("search", &query),
        );
        let mut model = lock(&shared);
        if model.nav_gen != gen || model.page != Page::Search {
            return;
        }
        model.search_loading = false;
        let mut movies = Vec::new();
        let mut series = Vec::new();
        let mut error = None;
        match movie_res {
            Ok(response) => movies = response.metas,
            Err(err) => error = Some(err),
        }
        match series_res {
            Ok(response) => series = response.metas,
            Err(err) => {
                if error.is_none() {
                    error = Some(err);
                }
            }
        }
        // Interleave movies and series, then rank exact/prefix/contains title matches first
        // while keeping the interleaved order for ties. This stops a long movie-only result
        // list from pushing every series out of the cut.
        let mut interleaved: Vec<(usize, MetaPreview)> = Vec::new();
        let mut mi = movies.into_iter().peekable();
        let mut si = series.into_iter().peekable();
        while mi.peek().is_some() || si.peek().is_some() {
            if let Some(item) = mi.next() {
                interleaved.push((interleaved.len(), item));
            }
            if let Some(item) = si.next() {
                interleaved.push((interleaved.len(), item));
            }
        }
        let needle = query.to_lowercase();
        let match_rank = |name: &str| -> u8 {
            let lower = name.to_lowercase();
            if lower == needle {
                0
            } else if lower.starts_with(&needle) {
                1
            } else if lower.contains(&needle) {
                2
            } else {
                3
            }
        };
        interleaved.sort_by_key(|(order, item)| (match_rank(&item.name), *order));
        let mut results: Vec<MetaPreview> = interleaved.into_iter().map(|(_, item)| item).collect();
        results.truncate(16);
        if results.is_empty() {
            model.search_results.clear();
            model.search_error = Some(match error {
                Some(err) => format!("Search failed: {}", describe_protocol(&err)),
                None => "No titles matched that search.".into(),
            });
            model.bump();
        } else {
            model.search_error = None;
            model.search_results = results;
            let queued = model.search_results.clone();
            let prefetch: Vec<(String, String)> = model
                .search_results
                .iter()
                .take(6)
                .map(|item| (item.kind.clone(), item.id.clone()))
                .collect();
            model.bump();
            drop(model);
            crate::cache::prefetch_meta_batch(prefetch);
            crate::lamplight::queue_posters(shared.clone(), queued);
        }
    });
}

pub fn search_key(shared: &Shared, index: usize) {
    let Some(label) = SEARCH_TILES.get(index).copied() else {
        return;
    };
    {
        let mut model = lock(shared);
        model.search_text_mode = false;
    }
    match label {
        "Clear" => {
            let mut model = lock(shared);
            model.search_query.clear();
            model.search_error = None;
            model.bump();
        }
        "Del" => {
            let mut model = lock(shared);
            model.search_query.pop();
            model.search_error = None;
            model.bump();
        }
        "Space" => {
            let mut model = lock(shared);
            if model.search_query.len() < 80 {
                model.search_query.push(' ');
            }
            model.search_error = None;
            model.bump();
        }
        ch => {
            let mut model = lock(shared);
            if model.search_query.len() < 80 {
                model.search_query.push_str(ch);
            }
            model.search_error = None;
            model.bump();
        }
    }
    schedule_search(shared, 260);
}

/// Run the current query now (the grid's Search key, or the OSK return key).
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn submit_search(shared: &Shared) {
    let empty = {
        let mut model = lock(shared);
        let query = model.search_query.trim().to_owned();
        if query.is_empty() {
            model.search_error = Some("Type something to search first.".into());
            model.bump();
            true
        } else {
            false
        }
    };
    if !empty {
        schedule_search(shared, 0);
    }
}

/// Resolve a TorBox cloud item to a playback URL: pick its largest video file, request the
/// download link in a worker, and store it as a play request for the platform loop.
pub fn play_item(shared: &Shared, item: &DownloadItem) {
    let key = {
        let model = lock(shared);
        model.api_key.clone()
    };
    let Some(key) = key else {
        let mut model = lock(shared);
        model.stream_error = Some("Sign in to TorBox first.".into());
        model.bump();
        return;
    };
    let Some(kind) = item.item_kind() else {
        let mut model = lock(shared);
        model.stream_error = Some("This TorBox item type cannot be streamed.".into());
        model.bump();
        return;
    };
    {
        let mut model = lock(shared);
        model.stream_note = Some("Choosing video file and requesting a stream…".into());
        model.stream_error = None;
        model.play_request = None;
        model.bump();
    }
    let item = item.clone();
    let shared = shared.clone();
    thread::spawn(move || {
        let client = TorBoxClient::net(Some(&key));
        let mut files = item.files.clone();
        if files.is_empty() {
            files = client.get_item_files(kind, item.id).unwrap_or_default();
        }
        let Some(file) = choose_video_file(&files) else {
            let mut model = lock(&shared);
            model.stream_note = None;
            model.stream_error = Some("No video file found inside this TorBox item.".into());
            model.bump();
            return;
        };
        match client.request_item_download_link(kind, item.id, Some(file.id)) {
            Ok(url) if !url.trim().is_empty() => {
                let mut model = lock(&shared);
                model.stream_note = Some("Starting playback…".into());
                model.stream_error = None;
                model.play_request = Some(make_play_request(&mut model, url, None));
                model.bump();
            }
            Ok(_) => {
                let mut model = lock(&shared);
                model.stream_note = None;
                model.stream_error = Some("TorBox returned an empty stream link.".into());
                model.bump();
            }
            Err(error) => {
                let mut model = lock(&shared);
                model.stream_note = None;
                model.stream_error =
                    Some(format!("Could not get stream link: {}", describe(&error)));
                model.bump();
            }
        }
    });
}

pub fn choose_video_file(files: &[TorrentFile]) -> Option<&TorrentFile> {
    const VIDEO_EXTS: &[&str] = &[
        "mkv", "mp4", "m4v", "avi", "mov", "ts", "m2ts", "webm", "wmv", "mpg", "mpeg", "flv",
    ];
    let extension = |file: &TorrentFile| {
        let name = file
            .name
            .as_deref()
            .or(file.short_name.as_deref())
            .unwrap_or("");
        name.rsplit_once('.')
            .map(|(_, ext)| ext.trim().to_ascii_lowercase())
            .filter(|ext| VIDEO_EXTS.contains(&ext.as_str()))
    };
    let mut videos: Vec<&TorrentFile> = files
        .iter()
        .filter(|file| extension(file).is_some())
        .collect();
    if videos.is_empty() {
        videos = files.iter().collect();
    }
    videos.into_iter().max_by_key(|file| file.size.unwrap_or(0))
}

pub fn take_playback(shared: &Shared) -> Option<PlayRequest> {
    let mut model = lock(shared);
    let request = model.play_request.take();
    if request.is_some() {
        model.stream_note = Some("Playing…".into());
    }
    request
}

pub fn playback_finished(shared: &Shared, error: Option<String>, progress: Option<PlayProgress>) {
    let mut model = lock(shared);
    if let Some(key) = model.active_history_key.take() {
        crate::history::record_progress(&key, progress.and_then(|p| p.position_ms));
        model.history_items = crate::history::recent_previews();
    }
    model.play_request = None;
    model.stream_note = None;
    model.stream_error = error;
    model.bump();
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
        let result = fetch_catalog(&crate::cache::CachedHttp, CINEMETA_BASE, &request);
        let mut model = lock(&shared);
        if model.nav_gen != gen || model.page != page {
            return;
        }
        model.catalog.loading = false;
        match result {
            Ok(response) => {
                model.catalog.items = response.metas;
                model.catalog.error = None;
                let prefetch: Vec<(String, String)> = model
                    .catalog
                    .items
                    .iter()
                    .take(8)
                    .map(|item| (item.kind.clone(), item.id.clone()))
                    .collect();
                model.bump();
                drop(model);
                crate::cache::prefetch_meta_batch(prefetch);
                return;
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
            ..DetailState::default()
        };
        model.detail.loading = true;
        model.page = Page::Detail;
        model.stream_error = None;
        model.stream_note = None;
        model.selected = None;
        model.bump();
        gen
    };
    let shared = shared.clone();
    let kind = kind.to_owned();
    let id = id.to_owned();
    thread::spawn(move || {
        let result = fetch_meta(&crate::cache::CachedHttp, CINEMETA_BASE, &kind, &id);
        let loaded = {
            let mut model = lock(&shared);
            if model.nav_gen != gen || model.page != Page::Detail {
                return;
            }
            model.detail.loading = false;
            match result {
                Ok(meta) => {
                    model.detail.meta = Some(meta);
                    model.detail.error = None;
                    model.bump();
                    true
                }
                Err(error) => {
                    model.detail.error = Some(describe_protocol(&error));
                    model.bump();
                    false
                }
            }
        };
        if loaded {
            start_stream_lookup(&shared);
        }
    });
}

#[derive(Clone, Default)]
pub struct StreamFacts {
    pub resolution: String,
    pub hdr: String,
    pub audio: String,
    pub size: String,
    /// Dolby Vision profile (8 default; 5/7 when named) for the URI Load declaration.
    pub dv_profile: Option<i64>,
}

impl StreamFacts {
    pub fn summary(&self) -> String {
        [&self.resolution, &self.hdr, &self.audio, &self.size]
            .into_iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join("  ·  ")
    }
}

fn find_size(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num = &lower[start..i];
            let mut j = i;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            let rest = &bytes[j..];
            if rest.starts_with(b"gb") && !rest.starts_with(b"gbs") {
                return format!("{num} GB");
            }
            if rest.starts_with(b"mb") && !rest.starts_with(b"mbs") {
                return format!("{num} MB");
            }
            if rest.starts_with(b"tb") {
                return format!("{num} TB");
            }
        } else {
            i += 1;
        }
    }
    String::new()
}

fn human_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GB {
        format!("{:.1} GB", bytes as f64 / GB)
    } else {
        format!("{:.0} MB", bytes as f64 / MB)
    }
}

/// Readable facts parsed from the stream's metadata; never guesses a missing fact.
pub fn stream_facts(stream: &Stream) -> StreamFacts {
    let mut text = String::new();
    for part in [
        stream.description.as_deref(),
        stream.name.as_deref(),
        stream.title.as_deref(),
        stream.behavior_hints.filename.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        text.push(' ');
        text.push_str(part);
    }
    let lower = text.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    // Release names separate tags with dots/underscores/brackets (`...2160p.DV.HDR...`),
    // so token checks must not rely on spaces around `DV`/`DoVi`.
    // Tokenize with every separator (including `+`) so `DV+HDR10+` yields `dv`, and also
    // recognize profile tags such as `DVHE.05`, `DVP5`, `DOVI` and `DV8`.
    let plain: Vec<&str> = lower
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let is_dv_token = |token: &str| {
        token == "dv"
            || token == "dovi"
            || token.starts_with("dvp")
            || token.starts_with("dvhe")
            || token.starts_with("dovi")
            || token
                .strip_prefix("dv")
                .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
    };
    let is_dv = lower.contains("dolby vision")
        || lower.contains("dolbyvision")
        || plain.iter().any(|token| is_dv_token(token))
        || plain.windows(2).any(|pair| pair == ["dolby", "vision"]);
    let resolution = if has(&["2160p", "2160", "4k", "uhd"]) {
        "4K"
    } else if has(&["1080p", "1080"]) {
        "1080p"
    } else if has(&["720p", "720"]) {
        "720p"
    } else if has(&["480p", "480"]) {
        "480p"
    } else {
        ""
    };
    let hdr = if is_dv {
        "Dolby Vision"
    } else if has(&["hdr10+", "hdr10plus", "hdr10 plus"]) {
        "HDR10+"
    } else if has(&["hdr10", "hdr 10"]) {
        "HDR10"
    } else if has(&["hlg"]) {
        "HLG"
    } else if !resolution.is_empty() {
        "SDR"
    } else {
        ""
    };
    let dv_profile = if is_dv {
        let has5 = lower.contains("dvhe.05")
            || plain.iter().any(|t| matches!(*t, "dv5" | "dvp5" | "dovi5"));
        let has7 = lower.contains("dvhe.07")
            || plain.iter().any(|t| matches!(*t, "dv7" | "dvp7" | "dovi7"));
        Some(if has5 {
            5
        } else if has7 {
            7
        } else {
            8
        })
    } else {
        None
    };
    let audio = if has(&["atmos"]) {
        "Atmos"
    } else if has(&["truehd", "true-hd", "true hd"]) {
        "TrueHD"
    } else if has(&["dts"]) {
        "DTS"
    } else if has(&["dd+", "ddp", "eac3", "e-ac-3", "eac-3"]) {
        "DD+"
    } else if has(&["aac"]) {
        "AAC"
    } else {
        ""
    };
    let size = stream
        .behavior_hints
        .video_size
        .filter(|bytes| *bytes > 0)
        .map(human_bytes)
        .or_else(|| {
            let found = find_size(&text);
            (!found.is_empty() && !found.starts_with("0 ")).then_some(found)
        })
        .unwrap_or_default();
    StreamFacts {
        resolution: resolution.to_owned(),
        hdr: hdr.to_owned(),
        audio: audio.to_owned(),
        size,
        dv_profile,
    }
}

fn stream_rank(facts: &StreamFacts) -> (u8, u8, u8, u8) {
    let res = match facts.resolution.as_str() {
        "4K" => 0,
        "1080p" => 1,
        "720p" => 2,
        "480p" => 3,
        _ => 4,
    };
    let hdr = match facts.hdr.as_str() {
        "Dolby Vision" => 0,
        "HDR10+" => 1,
        "HDR10" => 2,
        "HLG" => 3,
        "SDR" => 4,
        _ => 5,
    };
    let audio = match facts.audio.as_str() {
        "Atmos" => 0,
        "TrueHD" => 1,
        "DTS" => 2,
        "DD+" => 3,
        "AAC" => 4,
        _ => 5,
    };
    let size_known = if facts.size.is_empty() { 1 } else { 0 };
    (res, hdr, audio, size_known)
}

/// Select a specific series episode and resolve its streams immediately.
pub fn lookup_episode(shared: &Shared, video_id: &str, label: &str) {
    let (gen, token, kind) = {
        let mut model = lock(shared);
        if model.page != Page::Detail {
            return;
        }
        model.detail.stream_token = model.detail.stream_token.wrapping_add(1);
        let token = model.detail.stream_token;
        model.detail.auto_play = false;
        model.detail.stream_loading = true;
        model.detail.stream_error = None;
        model.detail.streams.clear();
        model.detail.stream_title = Some(label.to_owned());
        model.detail.stream_video_id = Some(video_id.to_owned());
        model.stream_error = None;
        model.bump();
        (model.nav_gen, token, model.detail.kind.clone())
    };
    spawn_stream_lookup(shared.clone(), gen, token, kind, video_id.to_owned());
}

/// Preview the sources for an episode once the highlight has rested (debounced 350ms). The
/// current list is cleared immediately so Play can never start the previously highlighted
/// episode while the new lookup is pending.
pub fn preview_episode(shared: &Shared, video_id: &str, label: &str) {
    let (gen, token, kind) = {
        let mut model = lock(shared);
        if model.page != Page::Detail {
            return;
        }
        if model.detail.stream_video_id.as_deref() == Some(video_id)
            && model.detail.stream_title.as_deref() == Some(label)
        {
            return;
        }
        model.detail.stream_token = model.detail.stream_token.wrapping_add(1);
        let token = model.detail.stream_token;
        model.detail.auto_play = false;
        model.detail.stream_loading = true;
        model.detail.stream_error = None;
        model.detail.streams.clear();
        model.detail.stream_title = Some(label.to_owned());
        model.detail.stream_video_id = Some(video_id.to_owned());
        model.stream_error = None;
        model.bump();
        (model.nav_gen, token, model.detail.kind.clone())
    };
    let shared = shared.clone();
    let video_id = video_id.to_owned();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(350));
        {
            let model = lock(&shared);
            if model.nav_gen != gen
                || model.page != Page::Detail
                || model.detail.stream_token != token
            {
                return;
            }
        }
        fetch_streams_for(shared, gen, token, kind, video_id);
    });
}

fn spawn_stream_lookup(shared: Shared, gen: u64, token: u64, kind: String, lookup_id: String) {
    thread::spawn(move || {
        fetch_streams_for(shared, gen, token, kind, lookup_id);
    });
}

fn stream_result_current(model: &TorBoxModel, gen: u64, token: u64) -> bool {
    model.nav_gen == gen && model.page == Page::Detail && model.detail.stream_token == token
}

fn fetch_streams_for(shared: Shared, gen: u64, token: u64, kind: String, lookup_id: String) {
    let Some(base) = stream_addon_base() else {
        let mut model = lock(&shared);
        if !stream_result_current(&model, gen, token) {
            return;
        }
        model.detail.stream_loading = false;
        model.detail.stream_error =
            Some("No stream addon configured (Settings / stream addon URL).".into());
        model.bump();
        return;
    };
    let result = fetch_streams(&crate::cache::CachedHttp, &base, &kind, &lookup_id);
    let mut model = lock(&shared);
    if !stream_result_current(&model, gen, token) {
        return;
    }
    model.detail.stream_loading = false;
    match result {
        Ok(streams) => {
            let mut usable = streams
                .into_iter()
                .filter(stream_playable)
                .collect::<Vec<_>>();
            usable.sort_by_key(|stream| stream_rank(&stream_facts(stream)));
            // Identical quality rows read as duplicates on the sheet: keep one per facts tuple.
            let mut seen = HashSet::new();
            usable.retain(|stream| {
                let facts = stream_facts(stream);
                seen.insert((facts.resolution, facts.hdr, facts.audio, facts.size))
            });
            usable.truncate(20);
            if usable.is_empty() {
                model.detail.stream_error =
                    Some("No playable streams found for this title.".into());
            } else {
                model.detail.stream_error = None;
                model.detail.streams = usable;
                if model.detail.auto_play {
                    model.detail.auto_play = false;
                    let first = model.detail.streams.first().cloned();
                    if let Some(url) = first.as_ref().and_then(|stream| stream.url.clone()) {
                        model.stream_note = Some("Starting stream 1…".into());
                        model.stream_error = None;
                        model.play_request =
                            Some(make_play_request(&mut model, url, first.as_ref()));
                    }
                }
            }
        }
        Err(error) => {
            model.detail.stream_error = Some(describe_stream_error(&error));
        }
    }
    model.bump();
}

/// Ask to play as soon as the in-flight source lookup lands (Play pressed while loading).
pub fn queue_play(shared: &Shared) {
    let mut model = lock(shared);
    model.detail.auto_play = true;
    model.bump();
}

/// Resolve playable links for the open detail title through the configured Stremio/Comet stream
/// addon (movies use the IMDb id; series use the first episode's id).
pub fn start_stream_lookup(shared: &Shared) {
    let (gen, token, kind, lookup_id) = {
        let mut model = lock(shared);
        if model.page != Page::Detail {
            return;
        }
        let Some(meta) = model.detail.meta.clone() else {
            return;
        };
        let kind = model.detail.kind.clone();
        let (lookup_id, label, remember) =
            if let Some(target) = model.detail.stream_video_id.clone() {
                (target, None, false)
            } else if kind == "series" {
                let episode = meta
                    .videos
                    .iter()
                    .find(|video| video.season.unwrap_or(0) >= 1 && video.episode.unwrap_or(0) >= 1)
                    .or_else(|| meta.videos.first());
                match episode {
                    Some(video) => (
                        video.id.clone(),
                        Some(format!(
                            "S{} E{}",
                            video.season.unwrap_or(1),
                            video.episode.unwrap_or(1)
                        )),
                        true,
                    ),
                    None => (meta.id.clone(), Some("First episode".to_string()), true),
                }
            } else {
                (meta.id.clone(), Some(String::new()), true)
            };
        if remember {
            model.detail.stream_title = label;
            model.detail.stream_video_id = Some(lookup_id.clone());
        }
        model.detail.stream_token = model.detail.stream_token.wrapping_add(1);
        let token = model.detail.stream_token;
        model.detail.stream_loading = true;
        model.detail.stream_error = None;
        model.detail.streams.clear();
        model.bump();
        (model.nav_gen, token, kind, lookup_id)
    };
    spawn_stream_lookup(shared.clone(), gen, token, kind, lookup_id);
}

fn stream_playable(stream: &Stream) -> bool {
    let is_sync = stream
        .name
        .as_deref()
        .is_some_and(|name| name.contains("Comet Sync"))
        || stream
            .description
            .as_deref()
            .is_some_and(|note| note.contains("Select this stream"));
    !is_sync
        && stream
            .url
            .as_deref()
            .is_some_and(|url| !url.trim().is_empty())
}

pub fn play_stream(shared: &Shared, index: usize) {
    let url = {
        let model = lock(shared);
        model
            .detail
            .streams
            .get(index)
            .and_then(|stream| stream.url.clone())
    };
    let Some(url) = url.filter(|value| !value.trim().is_empty()) else {
        let mut model = lock(shared);
        model.detail.stream_error = Some("This source has no direct playback link.".into());
        model.bump();
        return;
    };
    let mut model = lock(shared);
    if model.page == Page::Detail {
        model.stream_error = None;
    }
    model.stream_note = Some(format!("Starting stream {}…", index + 1));
    model.stream_error = None;
    model.detail.auto_play = false;
    let stream = model.detail.streams.get(index).cloned();
    model.play_request = Some(make_play_request(&mut model, url, stream.as_ref()));
    model.bump();
}

#[cfg(test)]
fn match_library(library: &[DownloadItem], meta: &Meta) -> Vec<DownloadItem> {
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
    let filter = |require_year: bool| -> Vec<DownloadItem> {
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
    matches.truncate(3);
    matches
}

#[cfg(test)]
fn significant_words(title: &str) -> Vec<String> {
    const STOP: &[&str] = &["the", "a", "an", "of", "and", "or", "to", "in", "for"];
    title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .filter(|word| word.len() >= 2 && !STOP.contains(&word.as_str()))
        .collect()
}

fn describe_stream_error(error: &ProtocolError) -> String {
    match error {
        ProtocolError::Fetch(nuvio_data::FetchError::TimedOut) => "Stream addon timed out.".into(),
        ProtocolError::Fetch(nuvio_data::FetchError::Transport) => {
            "Could not reach the stream addon.".into()
        }
        ProtocolError::Fetch(nuvio_data::FetchError::Status(status)) => {
            format!("Stream addon returned HTTP {status}.")
        }
        ProtocolError::Fetch(_) => "Stream addon answered with an unreadable response.".into(),
        ProtocolError::Parse(_) => "Stream addon answered with invalid JSON.".into(),
        ProtocolError::NotFound => "Stream addon has no entry for this title.".into(),
    }
}

/// The configured Stremio stream addon base URL (manifest URL with `/manifest.json` stripped).
/// Read from `NUVIO_STREAM_ADDON_URL`, a URL file, or the TV key-file directory; never logged.
pub fn stream_addon_base() -> Option<String> {
    if let Ok(value) = std::env::var("NUVIO_STREAM_ADDON_URL") {
        let value = value.trim();
        if !value.is_empty() {
            return Some(strip_manifest(value));
        }
    }
    let mut candidates = Vec::new();
    if let Ok(path) = std::env::var("NUVIO_STREAM_ADDON_FILE") {
        candidates.push(PathBuf::from(path));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join(".nuvio-stream.url"));
    }
    candidates.push(PathBuf::from(
        "/media/developer/space.nuviors.webos-stream.url",
    ));
    candidates.push(PathBuf::from(
        "/media/developer/space.nuviors.webos/stream.url",
    ));
    candidates.push(PathBuf::from("pkg/stream.url"));
    for path in candidates {
        if let Ok(text) = fs::read_to_string(&path) {
            let value = text.trim();
            if !value.is_empty() {
                return Some(strip_manifest(value));
            }
        }
    }
    None
}

fn strip_manifest(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/manifest.json")
        .unwrap_or(trimmed)
        .to_owned()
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
        Page::Movies | Page::Series | Page::Settings => {
            model.nav_gen = model.nav_gen.wrapping_add(1);
            model.page = Page::Home;
            model.selected = None;
            model.bump();
            true
        }
        Page::Library => {
            model.nav_gen = model.nav_gen.wrapping_add(1);
            model.page = Page::TorBox;
            model.selected = None;
            model.bump();
            true
        }
        Page::Search => {
            model.nav_gen = model.nav_gen.wrapping_add(1);
            model.page = Page::Home;
            model.search_loading = false;
            model.selected = None;
            model.bump();
            true
        }
        Page::SearchResults => {
            model.nav_gen = model.nav_gen.wrapping_add(1);
            model.page = Page::Search;
            model.search_loading = false;
            model.selected = None;
            model.bump();
            true
        }
        Page::TorBox => {
            model.cancel.store(true, Ordering::Relaxed);
            model.cancel = Arc::new(AtomicBool::new(false));
            model.page = Page::Settings;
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
        model.library = Arc::new(Vec::new());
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
    let library_result = client.list_downloads();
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
    model.library = Arc::new(Vec::new());
    model.library_view = LibraryView::default();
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
        let library_result = client.list_downloads();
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
        let result = client.list_downloads();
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
    model.library = Arc::new(Vec::new());
    model.library_view = LibraryView::default();
    model.search_query.clear();
    model.search_error = None;
    model.stream_note = None;
    model.stream_error = None;
    model.play_request = None;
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
        model.library = Arc::new(Vec::new());
        model.note = None;
        model.error = None;
        model.bump();
    }
}

fn apply_library(model: &mut TorBoxModel, result: Result<Vec<DownloadItem>, TorBoxError>) {
    match result {
        Ok(items) => {
            let items = Arc::new(items);
            if model.library_view.query.is_none() {
                model.library_view.items = items.clone();
            }
            model.library = items;
            model.error = None;
        }
        Err(error) => {
            model.library = Arc::new(Vec::new());
            model.library_view.items = Arc::new(Vec::new());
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

    fn library(names: &[&str]) -> Vec<DownloadItem> {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| DownloadItem {
                download_type: "torrent".into(),
                id: i as u64 + 1,
                name: Some((*name).to_owned()),
                ..DownloadItem::default()
            })
            .collect()
    }

    #[test]
    fn choose_video_file_prefers_the_largest_video_extension() {
        let files = vec![
            TorrentFile {
                id: 1,
                name: Some("readme.txt".into()),
                short_name: None,
                size: Some(500),
            },
            TorrentFile {
                id: 2,
                name: Some("sample.mkv".into()),
                short_name: None,
                size: Some(100),
            },
            TorrentFile {
                id: 3,
                name: Some("Movie.2160p.MKV".into()),
                short_name: None,
                size: Some(900),
            },
            TorrentFile {
                id: 4,
                name: Some("extras.mp4".into()),
                short_name: None,
                size: Some(300),
            },
        ];
        assert_eq!(choose_video_file(&files).map(|f| f.id), Some(3));
        assert_eq!(choose_video_file(&[]).map(|f| f.id), None);
    }

    fn test_model() -> Shared {
        Arc::new(Mutex::new(TorBoxModel {
            page: Page::Search,
            status: Status::SignedIn,
            user: None,
            library: Arc::new(Vec::new()),
            library_view: LibraryView::default(),
            search_query: String::new(),
            search_preedit: String::new(),
            search_text_mode: false,
            search_error: None,
            search_loading: false,
            stream_note: None,
            stream_error: None,
            play_request: None,
            note: None,
            error: None,
            selected: None,
            revision: 0,
            catalog: CatalogState::default(),
            detail: DetailState::default(),
            home: HomeState::default(),
            search_results: Vec::new(),
            history_items: Vec::new(),
            active_history_key: None,
            search_synopses: HashMap::new(),
            search_synopsis_pending: HashSet::new(),
            nav_gen: 0,
            api_key: Some("KEY".into()),
            cancel: Arc::new(AtomicBool::new(false)),
        }))
    }

    #[test]
    fn search_keyboard_edits_the_query() {
        let shared = test_model();
        let tile = |label: &str| {
            SEARCH_TILES
                .iter()
                .position(|candidate| *candidate == label)
                .unwrap()
        };
        search_key(&shared, tile("B"));
        search_key(&shared, tile("I"));
        search_key(&shared, tile("G"));
        search_key(&shared, tile("Space"));
        search_key(&shared, tile("B"));
        assert_eq!(lock(&shared).search_query, "BIG B");
        search_key(&shared, tile("Del"));
        assert_eq!(lock(&shared).search_query, "BIG ");
        search_key(&shared, tile("Clear"));
        assert_eq!(lock(&shared).search_query, "");
    }

    #[test]
    fn every_search_tile_has_a_unique_grid_position_and_neighbours_stay_in_bounds() {
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..SEARCH_TILES.len() {
            let (row, col) = search_tile_pos(i);
            assert!(seen.insert((row, col)), "duplicate position for tile {i}");
            assert_eq!(search_tile_index(row, col), Some(i));
        }
        assert_eq!(search_tile_index(3, 1), Some(31));
        assert_eq!(search_tile_index(3, 7), Some(36));
        assert_eq!(search_tile_index(3, 9), Some(38));
        assert_eq!(search_tile_index(4, 0), None);
    }

    #[test]
    fn playback_request_is_taken_once_and_finish_records_the_error() {
        let shared = test_model();
        lock(&shared).play_request = Some(PlayRequest {
            url: "https://cdn.example/video".into(),
            now_playing: NowPlaying::default(),
        });
        let request = take_playback(&shared).expect("request");
        assert_eq!(request.into_url(), "https://cdn.example/video");
        assert!(take_playback(&shared).is_none());
        playback_finished(
            &shared,
            Some("Playback is available on the television build only.".into()),
            None,
        );
        assert!(lock(&shared).stream_error.is_some());
        assert!(lock(&shared).stream_note.is_none());
    }

    #[test]
    fn stream_facts_read_resolution_hdr_audio_and_size() {
        let make = |description: &str, video_size: Option<u64>| nuvio_data::stream::Stream {
            name: Some("[TB] Comet".into()),
            title: Some("movie".into()),
            description: Some(description.into()),
            url: Some("https://example.invalid/video".into()),
            external_url: None,
            info_hash: None,
            file_idx: None,
            sources: Vec::new(),
            behavior_hints: nuvio_data::stream::StreamHints {
                video_size,
                ..Default::default()
            },
        };
        let facts = stream_facts(&make(
            "Dune 2021 2160p DV Atmos 18.4 GB · 4K Dolby Vision · HDR · AAC",
            None,
        ));
        assert_eq!(facts.resolution, "4K");
        assert_eq!(facts.hdr, "Dolby Vision");
        assert_eq!(facts.audio, "Atmos");
        assert_eq!(facts.size, "18.4 GB");
        let facts = stream_facts(&make("1080p HDR10 DTS", Some(3 * 1024 * 1024 * 1024)));
        assert_eq!(facts.resolution, "1080p");
        assert_eq!(facts.hdr, "HDR10");
        assert_eq!(facts.audio, "DTS");
        assert_eq!(facts.size, "3.0 GB");
        assert!(facts.summary().contains("1080p"));
        // Dotted release names must still classify Dolby Vision ahead of a plain HDR tag.
        let dv_release = stream_facts(&make(
            "Dune.2021.2160p.WEB-DL.DV.HDR10+.Atmos-GROUP",
            Some(62_000_000_000),
        ));
        assert_eq!(dv_release.hdr, "Dolby Vision");
        assert_eq!(dv_release.dv_profile, Some(8));
        assert_eq!(dv_release.audio, "Atmos");
        let dv_brackets = stream_facts(&make("[DOVI] Movie 2160p", None));
        assert_eq!(dv_brackets.hdr, "Dolby Vision");
        let dv5 = stream_facts(&make("Movie.2024.2160p.DVP5.WEB-DL.H265", None));
        assert_eq!(dv5.dv_profile, Some(5));
        for name in [
            "Movie.2024.2160p.DV+HDR10Plus.DDP5.1.H265",
            "Movie.2024.2160p.DVHE.05.DDP5.1.H265",
            "Movie.2024.2160p.DVP5.WEB-DL.H265",
            "Movie.2024.2160p.Dolby.Vision.H265",
            "Movie.2024.2160p.DoVi.HDR.H265",
        ] {
            assert_eq!(
                stream_facts(&make(name, None)).hdr,
                "Dolby Vision",
                "{name}"
            );
        }
        // A DVD rip must not be mistaken for DV.
        let dvd = stream_facts(&make("Old.Movie.1999.DVDRip.1080p.HDR", None));
        assert_ne!(dvd.hdr, "Dolby Vision");
        let dvd_encode = stream_facts(&make("Old.Movie.1999.DVDR.1080p.HDR", None));
        assert_ne!(dvd_encode.hdr, "Dolby Vision");
    }

    #[test]
    fn library_view_rows_cover_every_item_and_empty_keeps_one_back_row() {
        let mut model = TorBoxModel {
            page: Page::Library,
            status: Status::SignedIn,
            user: None,
            library: Arc::new(Vec::new()),
            library_view: LibraryView::default(),
            search_query: String::new(),
            search_preedit: String::new(),
            search_text_mode: false,
            search_error: None,
            search_loading: false,
            stream_note: None,
            stream_error: None,
            play_request: None,
            note: None,
            error: None,
            selected: None,
            revision: 0,
            catalog: CatalogState::default(),
            detail: DetailState::default(),
            home: HomeState::default(),
            search_results: Vec::new(),
            history_items: Vec::new(),
            active_history_key: None,
            search_synopses: HashMap::new(),
            search_synopsis_pending: HashSet::new(),
            nav_gen: 0,
            api_key: None,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        model.library_view.items = Arc::new(
            (0..20)
                .map(|i| DownloadItem {
                    id: i,
                    name: Some(format!("Item {i}")),
                    ..DownloadItem::default()
                })
                .collect(),
        );
        assert_eq!(library_row_count(&model), 20);
        model.library_view.items = Arc::new(Vec::new());
        assert_eq!(library_row_count(&model), 1);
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
    fn stream_addon_manifest_urls_reduce_to_the_addon_base() {
        assert_eq!(
            strip_manifest("https://comet.example/abc/manifest.json"),
            "https://comet.example/abc"
        );
        assert_eq!(
            strip_manifest("https://comet.example/abc/"),
            "https://comet.example/abc"
        );
        assert_eq!(
            strip_manifest("https://comet.example/abc"),
            "https://comet.example/abc"
        );
    }

    #[test]
    fn stream_playable_keeps_direct_links_and_drops_sync_entries() {
        let hints = nuvio_data::stream::StreamHints::default();
        let make = |name: &str, description: &str, url: Option<&str>| Stream {
            name: Some(name.into()),
            title: None,
            description: Some(description.into()),
            url: url.map(str::to_owned),
            external_url: None,
            info_hash: None,
            file_idx: None,
            sources: Vec::new(),
            behavior_hints: hints.clone(),
        };
        assert!(stream_playable(&make(
            "[TB⚡] Comet 1080p",
            "Big Buck Bunny 1080p",
            Some("https://play.example/1")
        )));
        assert!(!stream_playable(&make(
            "[TB🔄] Comet Sync",
            "Sync debrid account library now.",
            Some("https://play.example/sync")
        )));
        assert!(!stream_playable(&make(
            "[TB] Comet",
            "Select this stream, then retry this title in a few seconds.",
            Some("https://play.example/sync")
        )));
        assert!(!stream_playable(&make("[TB] Comet", "no link", None)));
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
