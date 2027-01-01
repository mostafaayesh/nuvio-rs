//! TorBox UI state and background workers.
//!
//! The screen thread never blocks on the network: actions set a model state, spawn a worker, and
//! bump `revision`; the host loop notices the revision, calls `Dispatcher::store_changed`, and the
//! screen invalidates its frame.

use std::collections::HashSet;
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
/// Debounce after the last typed key before the live search goes out (was 260 ms).
const SEARCH_DEBOUNCE_MS: u64 = 150;

pub type Shared = Arc<Mutex<TorBoxModel>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    TorBox,
    Downloads,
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
    pub query: Option<String>,
    #[allow(dead_code)]
    pub loading: bool,
    #[allow(dead_code)]
    pub error: Option<String>,
    /// Shared with `TorBoxModel::library` for the unfiltered view, so the list is stored once.
    pub items: Arc<Vec<DownloadItem>>,
}

impl Default for LibraryView {
    fn default() -> Self {
        Self {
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
    /// Resume position applied once the media reports ready (from play history).
    pub start_position_ms: Option<i64>,
    /// Readable source facts for the stats panel's "Source says" column.
    pub source: Option<StreamFacts>,
    /// Sanitised link host (host only, never path/query/credentials).
    pub link_host: Option<String>,
    /// File/container type from a fixed list (MKV, MP4, HLS, …).
    pub link_format: Option<String>,
    /// IntroDB lookup identity (IMDb id, season/episode for episodes).
    pub content_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub is_movie: bool,
    /// Next aired episode in season order (series only).
    pub next_episode: Option<crate::skip::NextEpisode>,
    /// Whether the true end may start the next episode by itself.
    pub advance_next: bool,
}

/// How a playback session ended.
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayEnd {
    #[default]
    Stopped,
    Ended,
    Next {
        by_itself: bool,
    },
}

/// Sanitised link host: scheme + host only, never path/query/userinfo/port. Private and loopback
/// IPs become "Local address"; other IPv4/IPv6 addresses become "IP address"; labels longer than
/// 32 bytes (they may be tokens) collapse to "…".
pub fn sanitize_link_host(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    let hostport = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(inner) = hostport.strip_prefix('[') {
        inner.split(']').next()?
    } else {
        hostport.split(':').next()?
    };
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    if host.contains(':')
        || (host.contains('.') && host.chars().all(|c| c.is_ascii_digit() || c == '.'))
    {
        return Some(
            if host.starts_with("127.")
                || host.starts_with("10.")
                || host.starts_with("192.168.")
                || host == "::1"
                || host.starts_with("fe80:")
            {
                "Local address".into()
            } else {
                "IP address".into()
            },
        );
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.iter().any(|label| label.len() > 32) {
        return Some("…".into());
    }
    Some(host)
}

/// Container type from the fixed list, preferring the release filename, then the URL path.
pub fn link_format_of(stream: Option<&Stream>, url: &str) -> Option<String> {
    fn ext_of(text: &str) -> Option<String> {
        let clean = text.split(['?', '#']).next()?.trim_end_matches('/');
        let ext = clean.rsplit('.').next()?.to_ascii_lowercase();
        match ext.as_str() {
            "mkv" => Some("MKV".into()),
            "mp4" | "m4v" => Some("MP4".into()),
            "m3u8" => Some("HLS".into()),
            "ts" => Some("TS".into()),
            "avi" => Some("AVI".into()),
            "webm" => Some("WEBM".into()),
            _ => None,
        }
    }
    stream
        .and_then(|s| {
            s.behavior_hints
                .filename
                .as_deref()
                .or_else(|| s.description.as_deref().and_then(|d| d.lines().next()))
                .or(s.title.as_deref())
                .or(s.name.as_deref())
        })
        .and_then(ext_of)
        .or_else(|| url.split(['?', '#']).next().and_then(ext_of))
}

/// How far a finished playback session reached; feeds play-history progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayProgress {
    pub position_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub end: PlayEnd,
    pub touched: bool,
}

/// The history slot tied to the active playback request.
#[derive(Clone, Debug, Default)]
struct ActiveHistory {
    key: String,
    video_id: Option<String>,
    label: Option<String>,
}

#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
struct NextLookupState {
    video_id: String,
    status: crate::skip::Lookup,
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
    info.link_host = sanitize_link_host(&url);
    info.link_format = link_format_of(stream, &url);
    if let Some(meta_id) = model.detail.meta.as_ref().map(|m| m.id.clone()) {
        let is_series = model.detail.kind == "series"
            || model
                .detail
                .meta
                .as_ref()
                .is_some_and(|m| m.kind == "series");
        let label = is_series
            .then(|| model.detail.stream_title.clone())
            .flatten();
        let video_id = is_series
            .then(|| model.detail.stream_video_id.clone())
            .flatten();
        info.start_position_ms =
            crate::history::resume_for(&meta_id, video_id.as_deref(), label.as_deref());
    }
    let key = crate::history::record_start(model, &info, stream);
    if let Some(key) = key {
        model.history_items = crate::history::recent_previews();
        let is_series = model.detail.kind == "series"
            || model
                .detail
                .meta
                .as_ref()
                .is_some_and(|m| m.kind == "series");
        model.active_history_key = Some(ActiveHistory {
            key,
            video_id: is_series
                .then(|| model.detail.stream_video_id.clone())
                .flatten(),
            label: is_series
                .then(|| model.detail.stream_title.clone())
                .flatten(),
        });
    }
    let is_series = model.detail.kind == "series"
        || model
            .detail
            .meta
            .as_ref()
            .is_some_and(|m| m.kind == "series");
    if let Some(meta) = model.detail.meta.as_ref() {
        info.content_id = Some(meta.id.clone());
        info.is_movie = !is_series;
        if is_series {
            if let Some(video) = model
                .detail
                .stream_video_id
                .as_deref()
                .and_then(|id| meta.videos.iter().find(|v| v.id == id))
            {
                info.season = video.season;
                info.episode = video.episode;
            }
        }
    }
    info.next_episode = if is_series {
        next_episode_for(model)
    } else {
        None
    };
    info.advance_next = crate::prefs::play_next() && model.auto_play_count < 3;
    model.active_next = info.next_episode.clone();
    model.next_lookup = None;
    PlayRequest {
        url,
        now_playing: info,
    }
}

/// The next already-aired regular episode in season order, crossing seasons; Specials never next.
pub fn next_episode_for(model: &TorBoxModel) -> Option<crate::skip::NextEpisode> {
    let meta = model.detail.meta.as_ref()?;
    let current = model.detail.stream_video_id.as_deref()?;
    let seasons = build_seasons(meta);
    let flat: Vec<usize> = seasons
        .iter()
        .filter(|season| season.number != 0)
        .flat_map(|season| season.episodes.iter().copied())
        .collect();
    let pos = flat.iter().position(|&idx| {
        meta.videos
            .get(idx)
            .is_some_and(|video| video.id == current)
    })?;
    for &idx in flat.iter().skip(pos + 1) {
        let Some(video) = meta.videos.get(idx) else {
            continue;
        };
        if !video_is_out(video) {
            continue;
        }
        let label = episode_short_label(video);
        let title = video
            .display_title()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Episode {}", video.episode.unwrap_or(0)));
        return Some(crate::skip::NextEpisode {
            video_id: video.id.clone(),
            label,
            title,
        });
    }
    None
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
        let hdr = f.hdr.to_ascii_lowercase();
        hdr.contains("hdr") || hdr.contains("dolby") || hdr.contains("hlg")
    });
    let source = facts.as_ref().map(|facts| StreamFacts {
        release: String::new(),
        ..facts.clone()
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
        start_position_ms: None,
        source,
        link_host: None,
        link_format: None,
        content_id: None,
        season: None,
        episode: None,
        is_movie: false,
        next_episode: None,
        advance_next: false,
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
    "Delete", "Clear",
];

/// Search keyboard layout: 30 px inset inside the pane, 12 px between keys both ways.
pub const SEARCH_KEY_X: f32 = 126.0;
pub const SEARCH_KEY_Y: f32 = 286.0;
pub const SEARCH_KEY_W: f32 = 100.0;
pub const SEARCH_KEY_H: f32 = 92.0;
pub const SEARCH_KEY_GAP: f32 = 12.0;
pub const SEARCH_KEY_PITCH_X: f32 = 112.0;
pub const SEARCH_KEY_PITCH_Y: f32 = 104.0;

/// Screen rect of a keyboard key (row 6 keys are two columns wide: 212 px).
pub fn search_tile_rect(index: usize) -> nuvio_ui::Rect {
    let (row, col) = search_tile_pos(index);
    let span = search_tile_span(index) as f32;
    nuvio_ui::Rect::new(
        SEARCH_KEY_X + col as f32 * SEARCH_KEY_PITCH_X,
        SEARCH_KEY_Y + row as f32 * SEARCH_KEY_PITCH_Y,
        SEARCH_KEY_W * span + SEARCH_KEY_GAP * (span - 1.0),
        SEARCH_KEY_H,
    )
}

/// Key under a pointer position (12 px gaps belong to the nearest key).
#[allow(dead_code)]
pub fn search_tile_at(x: f32, y: f32) -> Option<usize> {
    if x < SEARCH_KEY_X - SEARCH_KEY_GAP * 0.5 || y < SEARCH_KEY_Y - SEARCH_KEY_GAP * 0.5 {
        return None;
    }
    let col = ((x - SEARCH_KEY_X + SEARCH_KEY_GAP * 0.5) / SEARCH_KEY_PITCH_X).floor();
    let row = ((y - SEARCH_KEY_Y + SEARCH_KEY_GAP * 0.5) / SEARCH_KEY_PITCH_Y).floor();
    if col < 0.0 || row < 0.0 {
        return None;
    }
    let (col, row) = (col as usize, row as usize);
    search_tile_index(row, col)
}

/// Grid position (row, column) of a keyboard tile in the 6-column D-pad grid.
/// Rows 0-5 hold six keys each (A-Z, 0-9); row 6 holds Space, Delete and Clear, each spanning
/// two columns.
pub fn search_tile_pos(index: usize) -> (usize, usize) {
    if index < 36 {
        (index / 6, index % 6)
    } else {
        match index {
            36 => (6, 0),
            37 => (6, 2),
            _ => (6, 4),
        }
    }
}

pub fn search_tile_index(row: usize, col: usize) -> Option<usize> {
    match row {
        0..=5 if col < 6 => Some(row * 6 + col),
        6 => match col {
            0 | 1 => Some(36),
            2 | 3 => Some(37),
            4 | 5 => Some(38),
            _ => None,
        },
        _ => None,
    }
}

/// How many columns a tile spans (Space, Delete and Clear span two).
pub fn search_tile_span(index: usize) -> usize {
    if index >= 36 {
        2
    } else {
        1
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
    /// Selected filter key (`popular`, `new`, `highly`, `genre:<Name>`).
    pub filter: String,
    pub loading: bool,
    pub loading_more: bool,
    pub error: Option<String>,
    pub items: Vec<MetaPreview>,
    /// When the first page arrived.
    pub loaded: Option<Instant>,
}

/// A list is shown again without asking the network for this long (the catalog cache's lifetime).
const CATALOG_KEEP: Duration = Duration::from_secs(15 * 60);

/// Browse filters for a catalog kind: label + filter key.
pub fn catalog_filters(kind: &str) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = vec![
        ("Popular", "popular".to_string()),
        ("New", "new".to_string()),
        ("Highly rated", "highly".to_string()),
    ];
    let genres: &[&str] = if kind == "series" {
        &["Action", "Comedy", "Crime", "Drama", "Mystery", "Sci-Fi"]
    } else {
        &[
            "Action", "Comedy", "Crime", "Drama", "Horror", "Sci-Fi", "Thriller",
        ]
    };
    for genre in genres {
        out.push((genre, format!("genre:{genre}")));
    }
    out
}

fn catalog_request(kind: &str, key: &str, skip: u32) -> CatalogRequest {
    let request = if key == "new" {
        CatalogRequest::new(kind, "year")
    } else {
        CatalogRequest::new(kind, "top")
    };
    let request = if let Some(genre) = key.strip_prefix("genre:") {
        request.with_extra("genre", genre)
    } else {
        request
    };
    request.with_skip(skip)
}

/// Apply a browse filter: sets the catalog state and fetches its first page.
pub fn select_catalog_filter(shared: &Shared, key: &str) {
    let (page, kind, gen, skip_popular) = {
        let mut model = lock(shared);
        model.nav_gen = model.nav_gen.wrapping_add(1);
        let gen = model.nav_gen;
        let kind = model.catalog.kind.clone();
        model.catalog.filter = key.to_owned();
        model.catalog.items.clear();
        model.catalog.loading = true;
        model.catalog.loading_more = false;
        model.catalog.error = None;
        model.bump();
        (model.page, kind, gen, key == "popular")
    };
    let shared = shared.clone();
    let key = key.to_owned();
    thread::spawn(move || {
        let result = if key == "highly" {
            fetch_highly_rated(&kind)
        } else {
            fetch_catalog(
                &crate::cache::CachedHttp,
                CINEMETA_BASE,
                &catalog_request(&kind, &key, 0),
            )
            .map(|r| r.metas)
        };
        let mut model = lock(&shared);
        if model.nav_gen != gen || model.page != page {
            return;
        }
        model.catalog.loading = false;
        match result {
            Ok(mut items) => {
                if skip_popular {
                    // Popular filter key normalized to the default state.
                    model.catalog.filter = "popular".into();
                }
                model.catalog.items.append(&mut items);
                model.catalog.loaded = Some(Instant::now());
                model.catalog.error = None;
                model.bump();
            }
            Err(error) => {
                model.catalog.items.clear();
                model.catalog.error = Some(describe_protocol(&error));
                model.bump();
            }
        }
    });
}

/// Highly rated: top pages filtered to old, high-rating titles.
fn fetch_highly_rated(kind: &str) -> Result<Vec<MetaPreview>, ProtocolError> {
    let floor: f32 = if kind == "series" { 8.5 } else { 8.0 };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for page in 0..4u32 {
        let request = CatalogRequest::new(kind, "top").with_skip(page * 50);
        let response = fetch_catalog(&crate::cache::CachedHttp, CINEMETA_BASE, &request)?;
        for item in response.metas {
            let rating = item
                .imdb_rating
                .as_deref()
                .and_then(|v| v.trim().parse::<f32>().ok())
                .unwrap_or(0.0);
            let old = item
                .released
                .as_deref()
                .and_then(|v| v.get(..4))
                .and_then(|y| y.parse::<i32>().ok())
                .is_some_and(|y| y <= 2024);
            if rating >= floor && old && seen.insert(item.id.clone()) {
                out.push(item);
            }
        }
    }
    Ok(out)
}

/// Fetch the next page when focus nears the end of what is loaded (up to 200 titles).
pub fn load_more_catalog(shared: &Shared) {
    let (page, kind, key, skip, gen) = {
        let mut model = lock(shared);
        if model.catalog.loading || model.catalog.loading_more || model.catalog.items.len() >= 200 {
            return;
        }
        if model.catalog.filter == "highly" {
            return;
        }
        let gen = model.nav_gen;
        let skip = model.catalog.items.len() as u32;
        model.catalog.loading_more = true;
        (
            model.page,
            model.catalog.kind.clone(),
            model.catalog.filter.clone(),
            skip,
            gen,
        )
    };
    let shared = shared.clone();
    thread::spawn(move || {
        let result = fetch_catalog(
            &crate::cache::CachedHttp,
            CINEMETA_BASE,
            &catalog_request(&kind, &key, skip),
        );
        let mut model = lock(&shared);
        if model.nav_gen != gen || model.page != page {
            return;
        }
        model.catalog.loading_more = false;
        if let Ok(response) = result {
            let before = model.catalog.items.len();
            let mut added = response.metas;
            added.retain(|item| !model.catalog.items.iter().any(|i| i.id == item.id));
            model.catalog.items.append(&mut added);
            if model.catalog.items.len() != before {
                model.bump();
            }
        }
    });
}

#[derive(Default)]
pub struct DetailState {
    pub kind: String,
    pub meta: Option<Arc<Meta>>,
    pub loading: bool,
    pub error: Option<String>,
    pub streams: Vec<Stream>,
    /// Display strings parsed once when sources land (never recomputed per frame).
    pub rows: Vec<SourceRow>,
    pub seasons: Vec<SeasonIndex>,
    pub stream_loading: bool,
    /// Set while playback fails to start (shown beside Play; cleared on next move/choice).
    pub stream_error: Option<String>,
    /// Typed lookup state for the sources panel / Play line.
    pub stream_problem: Option<StreamProblem>,
    pub stream_title: Option<String>,
    /// Which episode/title the current sources belong to (the stream lookup id).
    pub stream_video_id: Option<String>,
    /// Monotonic token so stale in-flight stream lookups are discarded (episode switches).
    pub stream_token: u64,
    /// Start the first playable stream as soon as the in-flight lookup lands (Play pressed
    /// while sources were still loading).
    pub auto_play: bool,
    /// Manually chosen source index for the current episode (cleared on episode changes).
    pub picked: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamProblem {
    NoAddon,
    Empty,
    Unreachable,
    BadAnswer,
}

/// A season group built from Cinemeta `Meta.videos` with episode indexes into that vector.
#[derive(Clone, Debug, Default)]
pub struct SeasonIndex {
    pub number: u32,
    pub label: String,
    pub year: Option<String>,
    pub episodes: Vec<usize>,
}

pub fn build_seasons(meta: &Meta) -> Vec<SeasonIndex> {
    let mut groups: std::collections::BTreeMap<u32, Vec<usize>> = std::collections::BTreeMap::new();
    for (idx, video) in meta.videos.iter().enumerate() {
        let season = video.season.unwrap_or(0);
        groups.entry(season).or_default().push(idx);
    }
    let mut out: Vec<SeasonIndex> = Vec::new();
    for (number, mut episodes) in groups {
        episodes.sort_by_key(|idx| {
            let v = &meta.videos[*idx];
            (
                v.episode.unwrap_or(0),
                v.released.clone().unwrap_or_default(),
            )
        });
        let label = if number == 0 {
            "Specials".to_owned()
        } else {
            number.to_string()
        };
        let year = episodes.iter().find_map(|idx| {
            let text = meta.videos[*idx].released.as_deref()?;
            let y: String = text.chars().take(4).collect();
            (y.len() == 4 && y.chars().all(|c| c.is_ascii_digit())).then_some(y)
        });
        out.push(SeasonIndex {
            number,
            label,
            year,
            episodes,
        });
    }
    // Specials last; otherwise numeric season order.
    out.sort_by_key(|season| (season.number == 0, season.number));
    out
}

pub fn season_index_of(
    seasons: &[SeasonIndex],
    video_id: &str,
    meta: &Meta,
) -> Option<(usize, usize)> {
    for (si, season) in seasons.iter().enumerate() {
        for (ei, &idx) in season.episodes.iter().enumerate() {
            if meta.videos.get(idx).is_some_and(|v| v.id == video_id) {
                return Some((si, ei));
            }
        }
    }
    None
}

pub fn video_is_out(video: &MetaVideo) -> bool {
    let Some(released) = video.released.as_deref() else {
        return true;
    };
    let date: String = released.chars().take(10).collect();
    if date.len() < 10 {
        return true;
    }
    let today = local_today();
    date.as_str() <= today.as_str()
}

pub type MetaVideo = nuvio_data::Video;

fn local_today() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::localtime_r(&now, &mut tm) };
    if ok.is_null() {
        return "9999-12-31".to_owned();
    }
    format!(
        "{:04}-{:02}-{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday
    )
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
    /// Titles the user saved from Detail (local `library.json`); drives the Library page.
    pub saved: Vec<crate::library::SavedTitle>,
    /// Library filter: 0 = all, 1 = movies, 2 = series.
    pub library_filter: u8,
    pub search_query: String,
    /// True while the query is being edited with the simulator's physical keyboard (not the
    /// D-pad grid): arrows and OK then navigate the result strip instead of the letter grid.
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
    /// The other kind's list, kept so switching between Movies and Series is instant.
    pub catalog_other: CatalogState,
    pub detail: DetailState,
    pub home: HomeState,
    /// Home shelves built from history, saved titles and the loaded catalog (`shelves::build_now`).
    pub home_shelves: Vec<crate::shelves::Shelf>,
    pub search_results: Arc<Vec<MetaPreview>>,
    /// Recently played cards (Home's third row) mirrored from `history::recent_previews`.
    pub history_items: Vec<MetaPreview>,
    /// Key of the history entry belonging to the active playback request.
    active_history_key: Option<ActiveHistory>,
    /// Next episode of the active playback (for the end-of-episode transition).
    active_next: Option<crate::skip::NextEpisode>,
    /// Consecutive episodes started at end-of-file without a key press (stops at three).
    pub auto_play_count: u32,
    /// Prefetched source lookup state for the next episode.
    next_lookup: Option<NextLookupState>,
    /// Synopses fetched for search results while the open card rests on them.
    nav_gen: u64,
    api_key: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl TorBoxModel {
    fn bump(&mut self) {
        let history = crate::history::recent_entries();
        self.home_shelves =
            crate::shelves::build_now(&history, &self.saved, &self.home.items, &self.home.series);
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
        saved: crate::library::list(),
        library_filter: 0,
        search_query: String::new(),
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
        catalog_other: CatalogState::default(),
        detail: DetailState::default(),
        home: HomeState::default(),
        home_shelves: Vec::new(),
        search_results: Arc::new(Vec::new()),
        history_items: crate::history::recent_previews(),
        active_history_key: None,
        active_next: None,
        auto_play_count: 0,
        next_lookup: None,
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
        // Fetch movies and series concurrently so the catalog wait is one round trip, not two.
        let (movies, series) = std::thread::scope(|scope| {
            let movies = scope.spawn(|| {
                fetch_catalog(
                    &crate::cache::CachedHttp,
                    CINEMETA_BASE,
                    &CatalogRequest::new("movie", "top"),
                )
            });
            let series = fetch_catalog(
                &crate::cache::CachedHttp,
                CINEMETA_BASE,
                &CatalogRequest::new("series", "top"),
            );
            let movies = movies
                .join()
                .unwrap_or_else(|_| Err(ProtocolError::Parse("catalog worker panicked".into())));
            (movies, series)
        });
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
            model.bump();
            crate::profile::mark(&format!(
                "home: catalog loaded ({} movies, {} series)",
                model.home.items.len(),
                model.home.series.len()
            ));
            drop(model);
            crate::lamplight::queue_home_window(&shared, 0, 0);
            return;
        }
        model.bump();
    });
}

pub fn action_labels(model: &TorBoxModel) -> &'static [&'static str] {
    match model.status {
        Status::SignedOut => &["Sign in with TorBox"],
        Status::Starting | Status::Checking | Status::Awaiting { .. } => &["Cancel"],
        Status::SignedIn => &["Refresh library", "Sign out"],
    }
}

pub fn settings_labels(model: &TorBoxModel) -> Vec<String> {
    let reduced = crate::prefs::motion_mode().reduced();
    let motion = if reduced {
        "Motion: Reduced"
    } else {
        "Motion: Full"
    };
    let skip_prompts = if crate::prefs::skip_prompts() {
        "Skip prompts: On"
    } else {
        "Skip prompts: Off"
    };
    let keep_ok = if crate::prefs::keep_watching_play() {
        "OK on Keep watching: Play"
    } else {
        "OK on Keep watching: Open"
    }
    .to_string();
    let play_next = if crate::prefs::play_next() {
        "Play next episode: On"
    } else {
        "Play next episode: Off"
    };
    let subtitle_language = crate::prefs::subtitle_language();
    let subtitle = if subtitle_language.is_empty() {
        "Auto subtitles: Off".to_string()
    } else {
        format!("Auto subtitles: {subtitle_language}")
    };
    let mut labels: Vec<String> = Vec::with_capacity(9);
    if model.status == Status::SignedIn {
        labels.extend([
            "TorBox account".to_string(),
            "TorBox downloads".to_string(),
            "Refresh TorBox library".to_string(),
            "Sign out of TorBox".to_string(),
        ]);
    } else {
        labels.push("Connect TorBox account".to_string());
    }
    labels.extend([
        keep_ok,
        skip_prompts.to_string(),
        play_next.to_string(),
        subtitle,
        motion.to_string(),
        "Clear play history".to_string(),
    ]);
    labels
}

/// Settings split into sections: each entry is the global label index plus its text.
pub fn settings_sections(model: &TorBoxModel) -> Vec<(&'static str, Vec<(usize, String)>)> {
    let labels = settings_labels(model);
    let mut sections: Vec<(&'static str, Vec<(usize, String)>)> = vec![
        ("Playback", Vec::new()),
        ("Screen", Vec::new()),
        ("Privacy", Vec::new()),
        ("Account", Vec::new()),
        ("About", Vec::new()),
    ];
    for (i, label) in labels.into_iter().enumerate() {
        let section = if label.starts_with("OK on Keep watching")
            || label.starts_with("Skip prompts")
            || label.starts_with("Play next episode")
            || label.starts_with("Auto subtitles")
        {
            0
        } else if label.starts_with("Motion") {
            1
        } else if label.starts_with("Clear") {
            2
        } else {
            3
        };
        sections[section].1.push((i, label));
    }
    sections
}

pub fn search_results_row_count(model: &TorBoxModel) -> usize {
    model.search_results.len().max(1)
}

pub fn downloads_row_count(model: &TorBoxModel) -> usize {
    if model.status == Status::SignedIn {
        model.library.len().max(1)
    } else {
        1
    }
}

pub fn open_downloads(shared: &Shared) {
    let should_refresh = {
        let mut model = lock(shared);
        model.nav_gen = model.nav_gen.wrapping_add(1);
        model.page = Page::Downloads;
        model.selected = None;
        model.bump();
        model.status == Status::SignedIn && model.library.is_empty()
    };
    if should_refresh {
        refresh_library(shared);
    }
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
    model.saved.len().max(1)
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

/// Clear all play history and refresh Home's Keep-watching shelf.
pub fn clear_play_history(shared: &Shared) {
    crate::history::clear();
    let mut model = lock(shared);
    model.history_items = crate::history::recent_previews();
    model.bump();
}

fn settings_toggle(shared: &Shared, label: &str) -> bool {
    if label.starts_with("Clear play history") {
        clear_play_history(shared);
        return true;
    }
    if label.starts_with("OK on Keep watching") {
        crate::prefs::toggle_keep_watching_play();
    } else if label.starts_with("Skip prompts") {
        crate::prefs::toggle_skip_prompts();
    } else if label.starts_with("Play next episode") {
        crate::prefs::toggle_play_next();
    } else if label.starts_with("Motion") {
        crate::prefs::toggle_motion_mode();
    } else if label.starts_with("Auto subtitles") {
        crate::prefs::cycle_subtitle_language();
    } else {
        return false;
    }
    lock(shared).bump();
    true
}

#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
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
            let (labels, index) = {
                let model = lock(shared);
                let labels = settings_labels(&model);
                (labels, index as usize)
            };
            let len = labels.len();
            if index >= len {
                return;
            }
            if settings_toggle(shared, &labels[index]) {
                return;
            }
            match status {
                Status::SignedIn => match index {
                    0 => open_torbox(shared),
                    1 => open_downloads(shared),
                    2 => refresh_library(shared),
                    3 => sign_out(shared),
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
                0 => refresh_library(shared),
                1 => sign_out(shared),
                _ => {}
            },
        },
        Page::Downloads => {
            if status == Status::SignedIn {
                let item = { lock(shared).library.get(index as usize).cloned() };
                if let Some(item) = item.as_ref() {
                    play_item(shared, item);
                }
            }
        }
        Page::Library => {
            let saved = {
                let model = lock(shared);
                let filtered = library_filtered_indices(&model);
                filtered
                    .get(index as usize)
                    .and_then(|&saved_index| model.saved.get(saved_index))
                    .map(|item| (item.kind.clone(), item.id.clone()))
            };
            if let Some((kind, id)) = saved {
                open_detail(shared, &kind, &id);
            } else {
                open_catalog(shared, "movie");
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

/// Saved indices (into `model.saved`) that match the active Library filter.
pub fn library_filtered_indices(model: &TorBoxModel) -> Vec<usize> {
    model
        .saved
        .iter()
        .enumerate()
        .filter(|(_, entry)| match model.library_filter {
            1 => entry.kind == "movie",
            2 => entry.kind == "series",
            _ => true,
        })
        .map(|(index, _)| index)
        .collect()
}

pub fn cycle_library_filter(shared: &Shared, step: i32) {
    let mut model = lock(shared);
    let next = (model.library_filter as i32 + step).rem_euclid(3) as u8;
    if next != model.library_filter {
        model.library_filter = next;
        model.bump();
    }
}

pub fn open_library(shared: &Shared) {
    let mut model = lock(shared);
    model.nav_gen = model.nav_gen.wrapping_add(1);
    model.saved = crate::library::list();
    model.page = Page::Library;
    model.selected = None;
    model.stream_note = None;
    model.stream_error = None;
    model.bump();
}

/// Pin or unpin the open Detail title in the local library. Returns the new saved state.
pub fn toggle_library(shared: &Shared) -> bool {
    let meta = {
        let model = lock(shared);
        model.detail.meta.clone()
    };
    let Some(meta) = meta else {
        return false;
    };
    let saved = crate::library::toggle(&meta);
    let mut model = lock(shared);
    model.saved = crate::library::list();
    model.bump();
    saved
}

pub fn open_search(shared: &Shared) {
    let mut model = lock(shared);
    model.nav_gen = model.nav_gen.wrapping_add(1);
    model.page = Page::Search;
    model.search_query.clear();
    model.search_results = Arc::new(Vec::new());
    model.search_error = None;
    model.search_loading = false;
    model.search_text_mode = false;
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

/// Append committed text from the desktop simulator's physical keyboard to the query; this
/// enters text mode where arrows/OK move straight to the result strip. The television uses the
/// app's own D-pad letter grid instead of a system keyboard.
#[cfg_attr(feature = "wayland", allow(dead_code))]
pub fn type_text(shared: &Shared, text: &str) {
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
    model.search_text_mode = true;
    model.bump();
    drop(model);
    schedule_search(shared, SEARCH_DEBOUNCE_MS);
}

/// Leave text mode when a result is chosen from the strip.
pub fn clear_text_mode(shared: &Shared) {
    let mut model = lock(shared);
    if model.search_text_mode {
        model.search_text_mode = false;
        model.bump();
    }
}

/// Delete the last character of the search query (simulator physical keyboard).
#[cfg_attr(feature = "wayland", allow(dead_code))]
pub fn backspace_text(shared: &Shared) {
    let mut model = lock(shared);
    let changed = model.search_query.pop().is_some();
    if changed {
        model.search_error = None;
        model.bump();
    }
    drop(model);
    if changed {
        schedule_search(shared, SEARCH_DEBOUNCE_MS);
    }
}

/// Debounced live Cinemeta search for the Search page (movie + series, current query only).
#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
fn schedule_search(shared: &Shared, debounce_ms: u64) {
    let (query, gen) = {
        let mut model = lock(shared);
        model.nav_gen = model.nav_gen.wrapping_add(1);
        let gen = model.nav_gen;
        let query = model.search_query.trim().to_owned();
        if query.is_empty() {
            model.search_loading = false;
            model.search_results = Arc::new(Vec::new());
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
        // Both halves of the search go out together; the slower one sets the wait, not their sum.
        let (movie_res, series_res) = std::thread::scope(|scope| {
            let movie_res = scope.spawn(|| {
                fetch_catalog(
                    &crate::cache::CachedHttp,
                    CINEMETA_BASE,
                    &CatalogRequest::new("movie", "top").with_extra("search", &query),
                )
            });
            let series_res = fetch_catalog(
                &crate::cache::CachedHttp,
                CINEMETA_BASE,
                &CatalogRequest::new("series", "top").with_extra("search", &query),
            );
            let movie_res = movie_res
                .join()
                .unwrap_or_else(|_| Err(ProtocolError::Parse("search worker panicked".into())));
            (movie_res, series_res)
        });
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
            model.search_results = Arc::new(Vec::new());
            model.search_error = Some(match error {
                Some(err) => format!("Search failed: {}", describe_protocol(&err)),
                None => "No titles matched that search.".into(),
            });
            model.bump();
        } else {
            model.search_error = None;
            model.search_results = Arc::new(results);
            let queued: Vec<MetaPreview> = model.search_results.iter().take(6).cloned().collect();
            model.bump();
            drop(model);
            crate::lamplight::queue_posters_focus(shared.clone(), queued);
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
        "Delete" => {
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
    schedule_search(shared, SEARCH_DEBOUNCE_MS);
}

/// Resolve a TorBox cloud item to a playback URL: pick its largest video file, request the
/// download link in a worker, and store it as a play request for the platform loop.
#[allow(dead_code)]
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

#[allow(dead_code)]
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
    let mut next_to_play = None;
    {
        let mut model = lock(shared);
        if let Some(active) = model.active_history_key.take() {
            crate::history::record_progress(
                &active.key,
                active.video_id.as_deref(),
                active.label.as_deref(),
                progress.and_then(|p| p.position_ms),
                progress.and_then(|p| p.duration_ms),
            );
            model.history_items = crate::history::recent_previews();
        }
        if let Some(progress) = progress {
            if progress.touched {
                model.auto_play_count = 0;
            }
            if let PlayEnd::Next { by_itself } = progress.end {
                if by_itself {
                    model.auto_play_count = model.auto_play_count.saturating_add(1);
                } else {
                    model.auto_play_count = 0;
                }
                next_to_play = model.active_next.take();
            } else {
                model.active_next = None;
            }
        } else {
            model.active_next = None;
        }
        model.play_request = None;
        model.stream_note = None;
        model.stream_error = error;
        model.bump();
    }
    if let Some(next) = next_to_play {
        play_episode(shared, &next.video_id, &next.label);
    }
}

/// Return to a catalog page that is already loaded (used by the Back stack).
pub fn restore_catalog(shared: &Shared, kind: &str) {
    let mut model = lock(shared);
    model.page = if kind == "series" {
        Page::Series
    } else {
        Page::Movies
    };
    model.selected = None;
    // A page still loading when the title opened was dropped with it.
    model.catalog.loading_more = false;
    model.bump();
}

pub fn open_catalog(shared: &Shared, kind: &str) {
    let (page, gen) = {
        let mut model = lock(shared);
        model.nav_gen = model.nav_gen.wrapping_add(1);
        let gen = model.nav_gen;
        if model.catalog.kind != kind {
            let model = &mut *model;
            std::mem::swap(&mut model.catalog, &mut model.catalog_other);
        }
        let fresh = model.catalog.kind == kind
            && !model.catalog.items.is_empty()
            && model
                .catalog
                .loaded
                .is_some_and(|at| at.elapsed() < CATALOG_KEEP);
        if fresh {
            model.catalog.loading = false;
            model.catalog.loading_more = false;
            model.page = if kind == "series" {
                Page::Series
            } else {
                Page::Movies
            };
            model.selected = None;
            model.bump();
            return;
        }
        model.catalog = CatalogState {
            loaded: None,
            kind: kind.to_owned(),
            filter: "popular".into(),
            loading: true,
            loading_more: false,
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
                model.catalog.loaded = Some(Instant::now());
                model.catalog.error = None;
                model.bump();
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
                    model.detail.seasons = build_seasons(&meta);
                    model.detail.meta = Some(Arc::new(meta));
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

#[derive(Clone, Debug, Default)]
pub struct StreamFacts {
    pub resolution: String,
    pub hdr: String,
    pub audio: String,
    pub channels: String,
    pub origin: String,
    pub size: String,
    /// Release text used for the "Unlabelled source" fallback.
    pub release: String,
}

impl StreamFacts {
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.resolution.is_empty() {
            parts.push(self.resolution.clone());
        }
        if !self.hdr.is_empty() && self.hdr != "SDR" {
            parts.push(self.hdr.clone());
        }
        if !self.audio.is_empty() {
            parts.push(self.audio.clone());
        }
        if !self.size.is_empty() {
            parts.push(self.size.clone());
        }
        parts.join("  ·  ")
    }

    pub fn picture_label(&self) -> String {
        let mut parts = Vec::new();
        if !self.resolution.is_empty() {
            parts.push(self.resolution.as_str());
        }
        if !self.hdr.is_empty() && self.hdr != "SDR" {
            parts.push(self.hdr.as_str());
        }
        if parts.is_empty() {
            "Unlabelled source".to_owned()
        } else {
            parts.join(" ")
        }
    }

    pub fn detail_label(&self) -> String {
        let mut sound = match self.audio.as_str() {
            "Atmos" => "Dolby Atmos".to_owned(),
            "DD+" => "Dolby Digital Plus".to_owned(),
            other => other.to_owned(),
        };
        if !self.channels.is_empty() {
            if sound.is_empty() {
                sound = self.channels.clone();
            } else {
                sound.push(' ');
                sound.push_str(&self.channels);
            }
        }
        let mut parts = Vec::new();
        if !sound.is_empty() {
            parts.push(sound);
        }
        if !self.origin.is_empty() {
            parts.push(self.origin.clone());
        }
        if parts.is_empty() {
            let cleaned: String = self
                .release
                .chars()
                .map(|c| if c == '.' || c == '_' { ' ' } else { c })
                .collect();
            let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
            if cleaned.is_empty() {
                String::new()
            } else {
                truncate_text(&cleaned, 46)
            }
        } else {
            parts.join(" · ")
        }
    }
}

#[derive(Clone, Default)]
pub struct SourceRow {
    pub picture: String,
    pub detail: String,
    pub size: String,
}

/// Source-row indices that match the active Detail quality filter (None = all).
pub fn detail_visible_rows(rows: &[SourceRow], filter: Option<&str>) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| filter.is_none_or(|q| row.picture == q))
        .map(|(i, _)| i)
        .collect()
}

/// Distinct picture-quality groups in display order.
pub fn detail_qualities(rows: &[SourceRow]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        if !out.iter().any(|q| q == &row.picture) {
            out.push(row.picture.clone());
        }
    }
    out
}

pub fn source_row(stream: &Stream) -> SourceRow {
    let facts = stream_facts(stream);
    SourceRow {
        picture: facts.picture_label(),
        detail: facts.detail_label(),
        size: facts.size,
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

pub(crate) fn human_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GB {
        format!("{:.1} GB", bytes as f64 / GB)
    } else {
        format!("{:.0} MB", bytes as f64 / MB)
    }
}

fn size_to_bytes(size: &str) -> u64 {
    let mut parts = size.split_whitespace();
    let Some(num) = parts.next().and_then(|v| v.parse::<f64>().ok()) else {
        return 0;
    };
    let unit = parts.next().unwrap_or("MB");
    let mult = match unit {
        "TB" => 1024.0 * 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        _ => 1024.0 * 1024.0,
    };
    if unit == "TB" {
        (num * mult * 1024.0) as u64
    } else {
        (num * mult) as u64
    }
}

/// Readable facts parsed from the stream's metadata; never guesses a missing fact.
#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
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
    let audio = if has(&["atmos"]) {
        "Atmos"
    } else if has(&["truehd", "true-hd", "true hd"]) {
        "TrueHD"
    } else if has(&["dts-hd", "dtshd", "dts hd"]) {
        "DTS-HD"
    } else if has(&["dts"]) {
        "DTS"
    } else if has(&["dd+", "ddp", "eac3", "e-ac-3", "eac-3"]) {
        "DD+"
    } else if has(&["aac"]) {
        "AAC"
    } else {
        ""
    };
    let channels = lower
        .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .map(|token| token.trim_matches('.'))
        .find(|token| matches!(*token, "7.1" | "5.1" | "2.0"))
        .unwrap_or("")
        .to_owned();
    let token = |wanted: &str| plain.contains(&wanted);
    let origin = if token("remux") {
        "Blu-ray remux"
    } else if has(&["bluray", "blu ray", "bdrip", "brrip"]) {
        "Blu-ray"
    } else if has(&["webrip", "web-dl", "webdl"]) || token("web") {
        "Web"
    } else if token("hdtv") {
        "TV"
    } else if token("cam") || token("camrip") || token("ts") || token("telesync") {
        "Cinema recording"
    } else if has(&["dvdrip"]) || token("dvd") {
        "DVD"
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
        channels,
        origin: origin.to_owned(),
        size,
        release: text.trim().to_owned(),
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
        "DTS-HD" => 2,
        "DTS" => 3,
        "DD+" => 4,
        "AAC" => 5,
        _ => 6,
    };
    let size_known = if facts.size.is_empty() { 1 } else { 0 };
    (res, hdr, audio, size_known)
}

fn rank_streams(streams: &mut [Stream]) {
    streams.sort_by_key(|stream| {
        let facts = stream_facts(stream);
        let cinema = u8::from(facts.origin == "Cinema recording");
        let bytes = stream_size_bytes(stream).max(size_to_bytes(&facts.size));
        (cinema, stream_rank(&facts), std::cmp::Reverse(bytes))
    });
}

fn stream_size_bytes(stream: &Stream) -> u64 {
    stream
        .behavior_hints
        .video_size
        .filter(|bytes| *bytes > 0)
        .unwrap_or(0)
}

/// Select a specific series episode and resolve its streams immediately.
pub fn lookup_episode(shared: &Shared, video_id: &str, label: &str) {
    let (gen, token, kind) = {
        let mut model = lock(shared);
        if model.page != Page::Detail {
            return;
        }
        model.auto_play_count = 0;
        model.detail.stream_token = model.detail.stream_token.wrapping_add(1);
        let token = model.detail.stream_token;
        model.detail.auto_play = false;
        model.detail.stream_loading = true;
        model.detail.stream_error = None;
        model.detail.streams.clear();
        model.detail.rows.clear();
        model.detail.stream_problem = None;
        model.detail.picked = None;
        model.detail.stream_title = Some(label.to_owned());
        model.detail.stream_video_id = Some(video_id.to_owned());
        model.stream_error = None;
        model.bump();
        (model.nav_gen, token, model.detail.kind.clone())
    };
    spawn_stream_lookup(shared.clone(), gen, token, kind, video_id.to_owned());
}

/// Start or reuse the lookup for an automatically/selected next episode. The auto-play flag is
/// set under the same lock that starts the lookup so a fast cached answer cannot beat it.
pub fn play_episode(shared: &Shared, video_id: &str, label: &str) {
    let started = {
        let mut model = lock(shared);
        if model.page != Page::Detail {
            return;
        }
        if model.detail.stream_video_id.as_deref() == Some(video_id) {
            if model.detail.stream_loading {
                model.detail.auto_play = true;
                model.bump();
                return;
            }
            if !model.detail.streams.is_empty() {
                let idx = play_source_index(&model);
                if let Some(stream) = model.detail.streams.get(idx).cloned() {
                    if let Some(url) = stream.url.clone().filter(|u| !u.trim().is_empty()) {
                        model.stream_note = Some(format!("Starting stream {}…", idx + 1));
                        model.stream_error = None;
                        model.detail.auto_play = false;
                        model.detail.picked = Some(idx);
                        model.play_request =
                            Some(make_play_request(&mut model, url, Some(&stream)));
                        model.bump();
                        return;
                    }
                }
            }
        }
        model.detail.stream_token = model.detail.stream_token.wrapping_add(1);
        let token = model.detail.stream_token;
        model.detail.auto_play = true;
        model.detail.stream_loading = true;
        model.detail.stream_error = None;
        model.detail.streams.clear();
        model.detail.rows.clear();
        model.detail.stream_problem = None;
        model.detail.picked = None;
        model.detail.stream_title = Some(label.to_owned());
        model.detail.stream_video_id = Some(video_id.to_owned());
        model.stream_error = None;
        model.bump();
        Some((model.nav_gen, token, model.detail.kind.clone()))
    };
    if let Some((gen, token, kind)) = started {
        spawn_stream_lookup(shared.clone(), gen, token, kind, video_id.to_owned());
    }
}

#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn next_lookup_state(shared: &Shared, video_id: &str) -> crate::skip::Lookup {
    let model = lock(shared);
    match &model.next_lookup {
        Some(entry) if entry.video_id == video_id => entry.status,
        _ => crate::skip::Lookup::Finding,
    }
}

/// Warm the stream cache and discover whether the next episode has a playable source.
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn prefetch_next_episode(shared: &Shared, video_id: &str, kind: &str) {
    {
        let mut model = lock(shared);
        if model
            .next_lookup
            .as_ref()
            .is_some_and(|entry| entry.video_id == video_id)
        {
            return;
        }
        model.next_lookup = Some(NextLookupState {
            video_id: video_id.to_owned(),
            status: crate::skip::Lookup::Finding,
        });
        model.bump();
    }
    let shared = shared.clone();
    let video_id = video_id.to_owned();
    let kind = kind.to_owned();
    thread::spawn(move || {
        let status = match stream_addon_base() {
            Some(base) => match fetch_streams(&crate::cache::CachedHttp, &base, &kind, &video_id) {
                Ok(streams) => {
                    if streams.iter().any(stream_playable) {
                        crate::skip::Lookup::Ready
                    } else {
                        crate::skip::Lookup::Missing
                    }
                }
                Err(_) => crate::skip::Lookup::Missing,
            },
            None => crate::skip::Lookup::Missing,
        };
        let mut model = lock(&shared);
        if let Some(entry) = model.next_lookup.as_mut() {
            if entry.video_id == video_id {
                entry.status = status;
            }
        }
        model.bump();
    });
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
        model.detail.rows.clear();
        model.detail.stream_problem = None;
        model.detail.picked = None;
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
        model.detail.stream_problem = Some(StreamProblem::NoAddon);
        model.detail.rows.clear();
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
            rank_streams(&mut usable);
            // Identical quality rows read as duplicates on the sheet: keep one per facts tuple.
            let mut seen = HashSet::new();
            usable.retain(|stream| {
                let facts = stream_facts(stream);
                seen.insert((
                    facts.resolution,
                    facts.hdr,
                    facts.audio,
                    facts.channels,
                    facts.origin,
                    facts.size,
                ))
            });
            usable.truncate(20);
            if usable.is_empty() {
                model.detail.auto_play = false;
                model.detail.streams.clear();
                model.detail.rows.clear();
                model.detail.stream_problem = Some(StreamProblem::Empty);
            } else {
                model.detail.stream_problem = None;
                model.detail.rows = usable.iter().map(source_row).collect();
                model.detail.streams = usable;
                model.detail.picked = None;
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
        Err(_error) => {
            model.detail.auto_play = false;
            model.detail.stream_problem = Some(match _error {
                ProtocolError::Fetch(_) => StreamProblem::Unreachable,
                _ => StreamProblem::BadAnswer,
            });
        }
    }
    model.bump();
}

/// Ask to play as soon as the in-flight source lookup lands (Play pressed while loading).
pub fn queue_play(shared: &Shared) {
    let mut model = lock(shared);
    model.detail.auto_play = true;
    model.auto_play_count = 0;
    model.bump();
}

pub fn cancel_queued_play(shared: &Shared) {
    let mut model = lock(shared);
    if model.detail.auto_play || model.stream_note.is_some() {
        model.detail.auto_play = false;
        model.stream_note = None;
        model.bump();
    }
}

pub fn clear_play_error(shared: &Shared) {
    let mut model = lock(shared);
    if model.stream_error.take().is_some() {
        model.bump();
    }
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
        let is_series = kind == "series" || meta.kind == "series";
        let (lookup_id, label, remember) =
            if let Some(target) = model.detail.stream_video_id.clone() {
                (target, None, false)
            } else if is_series {
                let selected = preferred_episode_index(&meta, &model);
                match meta.videos.get(selected) {
                    Some(video) => (video.id.clone(), Some(episode_short_label(video)), true),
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
        model.detail.stream_problem = None;
        model.detail.stream_error = None;
        model.detail.streams.clear();
        model.detail.rows.clear();
        model.detail.picked = None;
        model.bump();
        (model.nav_gen, token, kind, lookup_id)
    };
    spawn_stream_lookup(shared.clone(), gen, token, kind, lookup_id);
}

pub fn episode_short_label(video: &nuvio_data::Video) -> String {
    let season = video.season.unwrap_or(1);
    let episode = video.episode.unwrap_or(0);
    if season == 0 {
        format!("Special {episode}")
    } else {
        format!("S{season} E{episode}")
    }
}

/// The default episode when a series opens: unfinished latest, else next out episode after the
/// last watched one (crossing seasons), else the first out regular episode, else the first
/// special.
fn preferred_episode_index(meta: &Meta, _model: &TorBoxModel) -> usize {
    let seasons = build_seasons(meta);
    let flat: Vec<usize> = seasons
        .iter()
        .flat_map(|season| season.episodes.iter().copied())
        .collect();
    let locate = |id: &str| -> Option<usize> {
        season_index_of(&seasons, id, meta)
            .and_then(|(si, ei)| seasons.get(si).and_then(|s| s.episodes.get(ei)).copied())
    };
    if let Some(id) = crate::history::latest_episode(&meta.id) {
        if let Some(idx) = locate(&id) {
            let finished = crate::history::episode_progress(&meta.id, &id)
                .is_some_and(|progress| progress.finished);
            if !finished {
                // Started but not finished: resume this episode even if only a few seconds in.
                return idx;
            }
            if let Some(pos) = flat.iter().position(|&i| i == idx) {
                for &next in flat.iter().skip(pos + 1) {
                    if meta.videos.get(next).is_some_and(video_is_out) {
                        return next;
                    }
                }
            }
        }
    }
    if let Some(&idx) = flat
        .iter()
        .find(|&&i| meta.videos.get(i).is_some_and(video_is_out))
    {
        return idx;
    }
    flat.first().copied().unwrap_or(0)
}

/// Streams the addon itself marks as not cached on the debrid service play as a Comet status
/// slate ("Not ready yet · MEDIA_NOT_CACHED_YET") or fail to resolve; they are dropped before
/// ranking so they never appear in the sheet. Cached rows carry ⚡, uncached ones ⬇.
fn stream_marked_uncached(stream: &Stream) -> bool {
    let mut text = String::new();
    for part in [
        stream.name.as_deref(),
        stream.title.as_deref(),
        stream.description.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        text.push(' ');
        text.push_str(part);
    }
    let lower = text.to_ascii_lowercase();
    lower.contains('\u{2b07}')
        || lower.contains("not cached")
        || lower.contains("n't cached")
        || lower.contains("not_cached")
        || lower.contains("media_not_cached")
        || lower.contains("no cache found")
        || lower.contains("no file found")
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
        && !stream_marked_uncached(stream)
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
    model.auto_play_count = 0;
    model.detail.picked = Some(index);
    let stream = model.detail.streams.get(index).cloned();
    model.play_request = Some(make_play_request(&mut model, url, stream.as_ref()));
    model.bump();
}

/// Play the current episode/title from 0:00 (ignores resume history).
pub fn play_from_start(shared: &Shared) {
    let stream_index = {
        let model = lock(shared);
        model
            .detail
            .picked
            .unwrap_or(0)
            .min(model.detail.streams.len().saturating_sub(1))
    };
    play_stream(shared, stream_index);
    let mut model = lock(shared);
    if let Some(request) = model.play_request.as_mut() {
        request.now_playing.start_position_ms = None;
    }
    model.bump();
}

/// The source index Play would use (manual pick, else best match row 0).
pub fn play_source_index(model: &TorBoxModel) -> usize {
    model
        .detail
        .picked
        .unwrap_or(0)
        .min(model.detail.streams.len().saturating_sub(1))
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
    candidates.extend(crate::platform::stream_addon_files());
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
            model.page = Page::Home;
            model.selected = None;
            model.bump();
            true
        }
        Page::Downloads => {
            model.nav_gen = model.nav_gen.wrapping_add(1);
            model.page = Page::Settings;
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
    let mut paths = crate::platform::torbox_key_files(id);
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
    fn next_episode_skips_specials_and_future_episodes_and_crosses_seasons() {
        let video =
            |id: &str, season: u32, ep: u32, released: &str, name: &str| nuvio_data::Video {
                id: id.into(),
                title: None,
                name: Some(name.into()),
                released: Some(released.into()),
                season: Some(season),
                episode: Some(ep),
                overview: None,
                thumbnail: None,
            };
        let mut series = meta("Show", None);
        series.kind = "series".into();
        series.videos = vec![
            video("tt1:0:1", 0, 1, "2020-01-01T00:00:00.000Z", "Special"),
            video("tt1:1:1", 1, 1, "2020-01-01T00:00:00.000Z", "Pilot"),
            video("tt1:1:2", 1, 2, "2020-01-02T00:00:00.000Z", "Second"),
            video("tt1:1:3", 1, 3, "2099-01-01T00:00:00.000Z", "Future"),
            video("tt1:2:1", 2, 1, "2020-02-01T00:00:00.000Z", "Return"),
        ];
        let mut model = TorBoxModel {
            page: Page::Detail,
            status: Status::SignedOut,
            user: None,
            library: Arc::new(Vec::new()),
            library_view: LibraryView::default(),
            saved: Vec::new(),
            library_filter: 0,
            search_query: String::new(),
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
            catalog_other: CatalogState::default(),
            detail: DetailState {
                kind: "series".into(),
                meta: Some(Arc::new(series)),
                stream_video_id: Some("tt1:1:1".into()),
                ..DetailState::default()
            },
            home: HomeState::default(),
            search_results: Arc::new(Vec::new()),
            home_shelves: Vec::new(),
            history_items: Vec::new(),
            active_history_key: None,
            active_next: None,
            auto_play_count: 0,
            next_lookup: None,
            nav_gen: 0,
            api_key: None,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let next = next_episode_for(&model).expect("next");
        assert_eq!(next.video_id, "tt1:1:2");
        assert_eq!(next.label, "S1 E2");
        assert_eq!(next.title, "Second");
        model.detail.stream_video_id = Some("tt1:1:2".into());
        let next = next_episode_for(&model).expect("cross season");
        assert_eq!(next.video_id, "tt1:2:1");
        model.detail.stream_video_id = Some("tt1:2:1".into());
        assert!(next_episode_for(&model).is_none());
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
            saved: Vec::new(),
            library_filter: 0,
            search_query: String::new(),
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
            catalog_other: CatalogState::default(),
            detail: DetailState::default(),
            home: HomeState::default(),
            search_results: Arc::new(Vec::new()),
            home_shelves: Vec::new(),
            history_items: Vec::new(),
            active_history_key: None,
            active_next: None,
            auto_play_count: 0,
            next_lookup: None,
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
        search_key(&shared, tile("Delete"));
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
        assert_eq!(search_tile_index(5, 1), Some(31));
        assert_eq!(search_tile_index(6, 1), Some(36));
        assert_eq!(search_tile_index(6, 3), Some(37));
        assert_eq!(search_tile_index(6, 5), Some(38));
        assert_eq!(search_tile_index(7, 0), None);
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
        assert_eq!(dv_release.audio, "Atmos");
        let dv_brackets = stream_facts(&make("[DOVI] Movie 2160p", None));
        assert_eq!(dv_brackets.hdr, "Dolby Vision");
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
            saved: Vec::new(),
            library_filter: 0,
            search_query: String::new(),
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
            catalog_other: CatalogState::default(),
            detail: DetailState::default(),
            home: HomeState::default(),
            search_results: Arc::new(Vec::new()),
            home_shelves: Vec::new(),
            history_items: Vec::new(),
            active_history_key: None,
            active_next: None,
            auto_play_count: 0,
            next_lookup: None,
            nav_gen: 0,
            api_key: None,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        model.saved = (0..20)
            .map(|i| crate::library::SavedTitle {
                id: format!("tt{i}"),
                kind: "movie".into(),
                name: format!("Item {i}"),
                ..crate::library::SavedTitle::default()
            })
            .collect();
        assert_eq!(library_row_count(&model), 20);
        model.saved.clear();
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

    #[test]
    fn link_host_hides_path_tokens_queries_ports_and_long_labels() {
        assert_eq!(
            sanitize_link_host("https://comet.elfhosted.com/playback/SECRET?token=KEY").as_deref(),
            Some("comet.elfhosted.com")
        );
        assert_eq!(
            sanitize_link_host("https://user:pass@nexus.tb-cdn.io:8443/dld/x").as_deref(),
            Some("nexus.tb-cdn.io")
        );
        assert_eq!(
            sanitize_link_host("https://192.168.1.5/secret").as_deref(),
            Some("Local address")
        );
        assert_eq!(
            sanitize_link_host("https://8.8.8.8/x").as_deref(),
            Some("IP address")
        );
        let long = "a".repeat(40);
        assert_eq!(
            sanitize_link_host(&format!("https://{long}.example.com/x")).as_deref(),
            Some("…")
        );
        assert_eq!(sanitize_link_host("not a url"), None);
    }

    #[test]
    fn link_format_uses_release_extension_or_path() {
        let stream: Stream = serde_json::from_value(serde_json::json!({
            "name": "[TB⚡] Comet 2160p",
            "description": "📄 Dune.2021.REMUX.mkv\n📹 hevc",
            "url": "https://example.invalid/playback/token"
        }))
        .unwrap();
        assert_eq!(
            link_format_of(Some(&stream), "https://example.invalid/p").as_deref(),
            Some("MKV")
        );
        assert_eq!(
            link_format_of(None, "https://cdn.example/master.m3u8?token=x").as_deref(),
            Some("HLS")
        );
        assert_eq!(
            link_format_of(None, "https://example.invalid/playback/x"),
            None
        );
    }

    #[test]
    fn uncached_comet_rows_are_dropped_before_the_sheet() {
        let stream = |name: &str, description: &str| Stream {
            name: Some(name.into()),
            title: None,
            description: Some(description.into()),
            url: Some("https://play.example/1".into()),
            external_url: None,
            info_hash: None,
            file_idx: None,
            sources: Vec::new(),
            behavior_hints: nuvio_data::stream::StreamHints::default(),
        };
        assert!(stream_playable(&stream(
            "[TB⚡] Comet 2160p",
            "📄 Dune.mkv\n📹 hevc"
        )));
        assert!(!stream_playable(&stream(
            "[TB⬇️] Comet 2160p",
            "📄 Dune.mkv\n📹 hevc"
        )));
        assert!(!stream_playable(&stream(
            "[TB] Comet",
            "This title isn't cached yet"
        )));
        assert!(!stream_playable(&stream(
            "[TB] Comet",
            "Ref: MEDIA_NOT_CACHED_YET"
        )));
    }

    #[test]
    fn stream_facts_read_channels_origin_and_unlabelled_fallback() {
        let stream: Stream = serde_json::from_value(serde_json::json!({
            "name": "x",
            "description": "Movie.2024.2160p.HDR10.DTS-HD.5.1.BluRay.REMUX",
            "url": "https://example.invalid/video"
        }))
        .unwrap();
        let facts = stream_facts(&stream);
        assert_eq!(facts.hdr, "HDR10");
        assert_eq!(facts.audio, "DTS-HD");
        assert_eq!(facts.channels, "5.1");
        assert_eq!(facts.origin, "Blu-ray remux");
        let row = source_row(&stream);
        assert_eq!(row.picture, "4K HDR10");
        assert!(row.detail.contains("DTS-HD 5.1"));
        assert!(row.detail.contains("Blu-ray remux"));

        let plain: Stream = serde_json::from_value(serde_json::json!({
            "name": "[TB] Comet",
            "description": "Some.Release.With.No.Tags",
            "url": "https://example.invalid/video"
        }))
        .unwrap();
        let row = source_row(&plain);
        assert_eq!(row.picture, "Unlabelled source");
        assert!(row.detail.contains("Some Release With No Tags"));
    }

    #[test]
    fn seasons_sort_specials_last_and_keep_episode_order() {
        let meta: Meta = serde_json::from_value(serde_json::json!({
            "id": "tt1",
            "type": "series",
            "name": "Test",
            "videos": [
                {"id": "s0e1", "season": 0, "episode": 1},
                {"id": "s2e3", "season": 2, "episode": 3},
                {"id": "s2e1", "season": 2, "episode": 1},
                {"id": "s1e1", "season": 1, "episode": 1}
            ]
        }))
        .unwrap();
        let seasons = build_seasons(&meta);
        let labels: Vec<&str> = seasons.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["1", "2", "Specials"]);
        let ids: Vec<&str> = seasons[1]
            .episodes
            .iter()
            .map(|&i| meta.videos[i].id.as_str())
            .collect();
        assert_eq!(ids, ["s2e1", "s2e3"]);
        assert_eq!(season_index_of(&seasons, "s2e3", &meta), Some((1, 1)));
    }
}
