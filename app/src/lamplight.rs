//! Lamplight: the Nuvio UI v3 visual kit and Home screen.
//!
//! One valley printed in six inks with blue noise; one glass for every surface that carries text or
//! controls; one card that opens from a poster; one lamp (Fire) marking where the arrows are.
//! See `docs/REDESIGN-V3.md`. Fixed palette for now: Dusk; Night/Morning follow later.

use crate::torbox_ui::{self, Shared, TorBoxModel};
use nuvio_data::{Meta, MetaPreview};
use nuvio_ui::{Painter, Rect};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::CString;
use std::os::raw::{c_char, c_int};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};

pub const W: f32 = 1920.0;
pub const H: f32 = 1080.0;

/// The shared Lamplight layout grid: every page's text and cards start on the same left
/// margin (96), end on the same right edge (1824) and use the same heading bands.
pub const MARGIN: f32 = 96.0;
pub const CONTENT_W: f32 = 1728.0;
pub const CONTENT_RIGHT: f32 = 1824.0;
/// Heading cap-band centre; subtitle band centre; first content band top. The bar ends at 112
/// and page titles sit 56 below it, with 32 between subtitle and body.
pub const TITLE_Y: f32 = 168.0;
pub const SUBTITLE_Y: f32 = 220.0;
pub const BODY_Y: f32 = 256.0;
/// Text inset inside cards and rows.
pub const PAD: f32 = 32.0;
// Interface colours (Dusk, docs/REDESIGN-V3.md section 2.2).
const CREAM: [f32; 4] = [1.0, 0.953, 0.886, 1.0];
const SAND: [f32; 4] = [0.918, 0.843, 0.761, 1.0];
const DUST: [f32; 4] = [0.776, 0.694, 0.62, 1.0];
const FIRE_DEFAULT: [f32; 4] = [1.0, 0.667, 0.298, 1.0];

// The lamp/interface accent is dynamic per selected title (extracted from its artwork); the
// renderer reads it through this thread-local so every screen shares one accent without threading
// it through every helper. Defaults to the Dusk Fire.
thread_local! {
    static ACCENT: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new(FIRE_DEFAULT) };
}

// Focus and selection ink is always the fixed Dusk Fire orange. The selected title's extracted
// artwork colour is an ambient tint only (valley wash), never on focus rings or top-bar pills.
pub fn fire() -> [f32; 4] {
    FIRE_DEFAULT
}

fn tint() -> [f32; 4] {
    ACCENT.with(|accent| accent.get())
}

/// Publish the selected title's extracted colour directly
/// surfaces and the canvas wash take its real hue; focus ink stays fixed Dusk Fire.
fn set_accent(color: [f32; 4]) {
    ACCENT.with(|accent| accent.set([color[0], color[1], color[2], 1.0]));
}
const INK: [f32; 4] = [0.129, 0.071, 0.055, 1.0];

// Text face ids carried in the existing `bold` argument (see crates/gfx/src/text.rs):
// 0 Inter Medium, 1 Inter Bold, 2 National Park Medium, 3 National Park Bold.
pub const FACE_MED: c_int = 2;
pub const FACE_BOLD: c_int = 3;

pub const NAV_LABELS: [&str; 6] = ["Home", "Movies", "Series", "Library", "Search", "Settings"];

/// The six Dusk inks from `docs/REDESIGN-V3.md`.
const DUSK: [[f32; 3]; 6] = [
    [
        0x1A as f32 / 255.0,
        0x0F as f32 / 255.0,
        0x1C as f32 / 255.0,
    ],
    [
        0x3A as f32 / 255.0,
        0x1A as f32 / 255.0,
        0x2B as f32 / 255.0,
    ],
    [
        0x6E as f32 / 255.0,
        0x2C as f32 / 255.0,
        0x39 as f32 / 255.0,
    ],
    [
        0xB5 as f32 / 255.0,
        0x50 as f32 / 255.0,
        0x3F as f32 / 255.0,
    ],
    [
        0xEC as f32 / 255.0,
        0x91 as f32 / 255.0,
        0x52 as f32 / 255.0,
    ],
    [
        0xFF as f32 / 255.0,
        0xDD as f32 / 255.0,
        0xA6 as f32 / 255.0,
    ],
];

fn with_alpha(col: [f32; 4], alpha: f32) -> [f32; 4] {
    [col[0], col[1], col[2], col[3] * alpha]
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---------------------------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------------------------

fn with_cstr(value: &str, f: impl FnOnce(*const c_char)) {
    if let Ok(c) = CString::new(value) {
        f(c.as_ptr());
    }
}

pub fn text_width(value: &str, size: c_int, face: c_int) -> f32 {
    let mut width = 0.0;
    with_cstr(value, |ptr| {
        width = nuvio_gfx::text::text_width(ptr, size, face);
    });
    width
}

#[allow(clippy::too_many_arguments)]
pub fn text(
    p: Painter,
    value: &str,
    x: f32,
    y: f32,
    size: c_int,
    color: [f32; 4],
    align: c_int,
    face: c_int,
) {
    with_cstr(value, |ptr| {
        p.text(ptr, x, y, size, color, align, face);
    });
}

/// Text vertically centred on `cy` via the font's own baseline model.
#[allow(clippy::too_many_arguments)]
pub fn text_vcenter(
    p: Painter,
    value: &str,
    x: f32,
    cy: f32,
    size: c_int,
    color: [f32; 4],
    align: c_int,
    face: c_int,
) {
    let y = nuvio_gfx::text::text_vcenter_y(size, face, cy);
    text(p, value, x, y, size, color, align, face);
}

/// Greedy word wrap to `max_width`; returns at most `max_lines`, ellipsising the last when cut.
fn wrap_lines(
    value: &str,
    size: c_int,
    face: c_int,
    max_width: f32,
    max_lines: usize,
) -> Vec<String> {
    let words: Vec<&str> = value.split_whitespace().collect();
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut i = 0usize;
    while i < words.len() && lines.len() < max_lines {
        let word = words[i];
        if line.is_empty() {
            line = word.to_string();
            i += 1;
            continue;
        }
        let candidate = format!("{line} {word}");
        if text_width(&candidate, size, face) <= max_width {
            line = candidate;
            i += 1;
        } else {
            lines.push(std::mem::take(&mut line));
            if lines.len() == max_lines {
                break;
            }
            line = word.to_string();
            i += 1;
        }
    }
    if !line.is_empty() {
        if lines.len() < max_lines {
            lines.push(line);
        } else if let Some(last) = lines.last_mut() {
            *last = ellipsis_to_width(&(last.clone() + "…"), size, face, max_width);
        }
    }
    if i < words.len() {
        if let Some(last) = lines.last_mut() {
            *last = ellipsis_to_width(&(last.clone() + "…"), size, face, max_width);
        }
    }
    lines
}

fn ellipsis_to_width(value: &str, size: c_int, face: c_int, max_width: f32) -> String {
    let mut out: String = value.to_string();
    while out.chars().count() > 1 && text_width(&(out.clone() + "…"), size, face) > max_width {
        out.pop();
    }
    if !(out.ends_with('…') || out.ends_with("...")) {
        out.push('…');
    }
    out
}

fn ellipsis_to_fit(value: &str, size: c_int, face: c_int, max_width: f32) -> String {
    if text_width(value, size, face) <= max_width {
        return value.to_string();
    }
    ellipsis_to_width(value, size, face, max_width)
}

/// Shrink a title in 2px steps down to 70% then ellipsis (Lamplight title rule).
fn fit_title(value: &str, size: c_int, face: c_int, max_width: f32) -> (String, c_int) {
    let floor = ((size as f32 * 0.70).round() as c_int).max(20);
    let mut current = size;
    while current > floor && text_width(value, current, face) > max_width {
        current -= 2;
    }
    (ellipsis_to_fit(value, current, face, max_width), current)
}

// ---------------------------------------------------------------------------------------------
// Artwork grades (workers and init)
// ---------------------------------------------------------------------------------------------

fn ink(i: usize) -> [f32; 4] {
    let c = DUSK[i];
    [c[0], c[1], c[2], 1.0]
}

// ---------------------------------------------------------------------------------------------
// Artwork store (workers)
// ---------------------------------------------------------------------------------------------

struct PlateArt {
    full: Vec<u8>,
}

#[derive(Default)]
struct ArtStore {
    /// Decoded pixels waiting for the main thread's GL upload (freed right after upload).
    plates: HashMap<String, PlateArt>,
    skies: HashMap<String, Vec<u8>>,
    /// Ids whose GPU textures already live in the screen state (never re-fetch or duplicate).
    uploaded_plates: HashSet<String>,
    uploaded_skies: HashSet<String>,
    /// Per-title accent colour extracted from the artwork (drives the dynamic UI palette).
    accents: HashMap<String, [f32; 4]>,
    /// Backdrop brightness behind the navigation line and the clock (see `sky_peak`).
    peaks: HashMap<String, f32>,
    pending_plates: HashSet<String>,
    pending_skies: HashSet<String>,
    failed_plates: HashSet<String>,
    failed_skies: HashSet<String>,
    /// Transparent title logo pixels (RGBA, trimmed and fitted inside 420x150).
    logos: HashMap<String, LogoArt>,
    pending_logos: HashSet<String>,
    uploaded_logos: HashSet<String>,
    failed_logos: HashSet<String>,
    /// Episode still pixels waiting for upload (312x176 RGBA), keyed by Cinemeta video id.
    stills: HashMap<String, Vec<u8>>,
    pending_stills: HashSet<String>,
    uploaded_stills: HashSet<String>,
    failed_stills: HashSet<String>,
}

#[derive(Clone)]
struct LogoArt {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

static ART: OnceLock<Mutex<ArtStore>> = OnceLock::new();

fn art_store() -> &'static Mutex<ArtStore> {
    ART.get_or_init(|| Mutex::new(ArtStore::default()))
}

fn lock_art() -> MutexGuard<'static, ArtStore> {
    art_store()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The backdrop can be shown now, or is known not to exist (the plain canvas shows instead).
fn sky_settled(id: &str) -> bool {
    let store = lock_art();
    store.skies.contains_key(id)
        || store.uploaded_skies.contains(id)
        || store.failed_skies.contains(id)
}

fn poster_url(item: &MetaPreview) -> Option<String> {
    let url = item.poster.as_deref()?;
    if url.is_empty() {
        return None;
    }
    // The screen draws posters 216x324; Metahub's "small" is 300x450 WEBP (about 27 KB versus
    // 205 KB for "large") - enough pixels to downscale cleanly with a large traffic saving.
    Some(
        url.replace("/poster/large/", "/poster/small/")
            .replace("/poster/medium/", "/poster/small/"),
    )
}

fn background_url(item: &MetaPreview) -> String {
    match item.background.as_deref().filter(|u| !u.is_empty()) {
        Some(url) => url
            .replace("/background/small/", "/background/medium/")
            .replace("/background/large/", "/background/medium/"),
        None => format!(
            "https://images.metahub.space/background/medium/{}/img",
            item.id
        ),
    }
}

/// Episode stills are drawn 324x182. Metahub serves w300 (~16 KB), w500 (~36 KB), w780
/// (~76 KB) and original (~375 KB); w500 covers the draw size with about half the bytes of w780.
fn still_url(url: &str) -> String {
    if url.contains("episodes.metahub.space") {
        url.replace("/w780.", "/w500.")
            .replace("/original.", "/w500.")
    } else {
        url.to_owned()
    }
}

/// Global cap on concurrent asset network requests across posters, stills, logos and skies.
const MAX_ASSET_REQUESTS: usize = 4;

type AssetJob = Box<dyn FnOnce() + Send + 'static>;

/// Persistent asset workers: exactly `MAX_ASSET_REQUESTS` threads live for the app's lifetime,
/// each reusing its libcurl easy handle. That keeps the TCP connection and TLS session cache hot
/// across batches (not just within one batch) because libcurl's cache lives on the easy handle.
struct AssetQueues {
    urgent: VecDeque<AssetJob>,
    normal: VecDeque<AssetJob>,
}

struct AssetPool {
    queues: Mutex<AssetQueues>,
    cv: Condvar,
}

static ASSET_POOL: OnceLock<std::sync::Arc<AssetPool>> = OnceLock::new();
static STILL_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static POSTER_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn asset_pool() -> &'static std::sync::Arc<AssetPool> {
    ASSET_POOL.get_or_init(|| {
        let pool = std::sync::Arc::new(AssetPool {
            queues: Mutex::new(AssetQueues {
                urgent: VecDeque::new(),
                normal: VecDeque::new(),
            }),
            cv: Condvar::new(),
        });
        for _ in 0..MAX_ASSET_REQUESTS {
            let worker = pool.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let mut queues = worker.queues.lock().unwrap_or_else(|p| p.into_inner());
                    loop {
                        if let Some(job) = queues.urgent.pop_front() {
                            break Some(job);
                        }
                        if let Some(job) = queues.normal.pop_front() {
                            break Some(job);
                        }
                        queues = worker.cv.wait(queues).unwrap_or_else(|p| p.into_inner());
                    }
                };
                if let Some(job) = job {
                    job();
                }
            });
        }
        pool
    })
}

/// Submit asset jobs to the shared pool. The first job (focused poster / selected episode
/// still) goes to the urgent lane picked ahead of all queued normal work.
fn spawn_asset_workers<F>(jobs: Vec<(String, String)>, work: F)
where
    F: Fn(String, String) + Send + Sync + 'static,
{
    if jobs.is_empty() {
        return;
    }
    let work = std::sync::Arc::new(work);
    let pool = asset_pool();
    let mut iter = jobs.into_iter();
    let mut queues = pool.queues.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((id, url)) = iter.next() {
        let work = work.clone();
        queues.urgent.push_back(Box::new(move || work(id, url)));
    }
    for (id, url) in iter {
        let work = work.clone();
        queues.normal.push_back(Box::new(move || work(id, url)));
    }
    drop(queues);
    pool.cv.notify_all();
}

/// Queue posters for the given items on one worker. Pending ids are claimed synchronously so
/// repeated calls (e.g. a redraw) never spawn duplicate workers.
pub fn queue_posters(shared: Shared, items: Vec<MetaPreview>) {
    queue_posters_inner(shared, items, false);
}

/// Main-window poster queue: supersedes older main-window jobs still waiting in the pool.
pub fn queue_posters_focus(shared: Shared, items: Vec<MetaPreview>) {
    queue_posters_inner(shared, items, true);
}

fn queue_posters_inner(shared: Shared, items: Vec<MetaPreview>, cancel_previous: bool) {
    let mut jobs: Vec<(String, String)> = Vec::new();
    {
        let mut store = lock_art();
        for item in &items {
            let Some(url) = poster_url(item) else {
                continue;
            };
            if store.plates.contains_key(&item.id)
                || store.uploaded_plates.contains(&item.id)
                || store.pending_plates.contains(&item.id)
                || store.failed_plates.contains(&item.id)
            {
                continue;
            }
            store.pending_plates.insert(item.id.clone());
            jobs.push((item.id.clone(), url));
        }
    }
    if jobs.is_empty() {
        return;
    }
    let epoch = if cancel_previous {
        POSTER_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
    } else {
        0
    };
    let shared_worker = shared.clone();
    spawn_asset_workers(jobs, move |id, url| {
        if epoch != 0 && POSTER_EPOCH.load(std::sync::atomic::Ordering::Relaxed) != epoch {
            lock_art().pending_plates.remove(&id);
            return;
        }
        let result = fetch_bytes(&url).and_then(|bytes| build_plate(&bytes));
        {
            let mut store = lock_art();
            store.pending_plates.remove(&id);
            match result {
                Some((art, accent)) => {
                    if let Some(accent) = accent {
                        store.accents.entry(id.clone()).or_insert(accent);
                    }
                    store.plates.insert(id, art);
                }
                None => {
                    store.failed_plates.insert(id);
                }
            }
        }
        torbox_ui::notify_changed(&shared_worker);
    });
}

fn queue_sky(shared: &Shared, id: String, url: String) {
    {
        let mut store = lock_art();
        if store.skies.contains_key(&id)
            || store.uploaded_skies.contains(&id)
            || store.pending_skies.contains(&id)
            || store.failed_skies.contains(&id)
        {
            return;
        }
        store.pending_skies.insert(id.clone());
    }
    let shared = shared.clone();
    spawn_asset_workers(vec![(id, url)], move |id, url| {
        let result = fetch_bytes(&url).and_then(|bytes| build_sky(&bytes));
        {
            let mut store = lock_art();
            store.pending_skies.remove(&id);
            match result {
                Some((sky, accent)) => {
                    store.peaks.insert(id.clone(), sky_peak(&sky));
                    if let Some(accent) = accent {
                        // The poster accent stays authoritative (stable ring while the sky
                        // downloads); the backdrop colour only fills in for titles without one.
                        store.accents.entry(id.clone()).or_insert(accent);
                    }
                    store.skies.insert(id, sky);
                }
                None => {
                    store.failed_skies.insert(id);
                }
            }
        }
        torbox_ui::notify_changed(&shared);
    });
}

/// Queue the six posters visible from `focus` onward on one Home row.
pub fn queue_home_window(shared: &Shared, row: usize, focus: usize) {
    let items = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let items = row_items(&model, row);
        let start = focus.min(items.len());
        items
            .iter()
            .skip(start)
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
    };
    if !items.is_empty() {
        queue_posters_focus(shared.clone(), items);
    }
}

fn row_items(model: &TorBoxModel, row: usize) -> &[MetaPreview] {
    if let Some(shelf) = model.home_shelves.get(row) {
        return &shelf.items;
    }
    match row {
        0 => &model.home.items,
        1 if !model.home.series.is_empty() => &model.home.series,
        1 => &model.history_items,
        _ => &model.history_items,
    }
}

fn home_rows(model: &TorBoxModel) -> usize {
    if !model.home_shelves.is_empty() {
        return model.home_shelves.len();
    }
    1 + usize::from(!model.home.series.is_empty()) + usize::from(!model.history_items.is_empty())
}

fn fetch_bytes(url: &str) -> Option<std::sync::Arc<[u8]>> {
    if let Some(bytes) = crate::cache::get_fresh_arc(url) {
        return Some(bytes);
    }
    let fetched = if !nuvio_net::net::global_init() || !nuvio_net::net::available() {
        None
    } else {
        nuvio_net::net::https_get_public_asset(url, 6 * 1024 * 1024)
            .ok()
            .filter(|resp| resp.ok())
            .map(|resp| resp.body)
    };
    match fetched {
        Some(bytes) => {
            let bytes: std::sync::Arc<[u8]> = bytes.into();
            crate::cache::note_network(url, bytes.len());
            crate::cache::put(url, &bytes);
            Some(bytes)
        }
        None => {
            if let Some(bytes) = crate::cache::get_stale_arc(url) {
                crate::cache::note_stale_cache_hit();
                Some(bytes)
            } else {
                None
            }
        }
    }
}

fn decode_rgba(bytes: &[u8]) -> Option<image::RgbaImage> {
    let (w, h, rgba) = nuvio_gfx::img::img_decode_owned(bytes)?;
    image::RgbaImage::from_raw(w, h, rgba)
}

fn cover_resize(img: &image::RgbaImage, tw: u32, th: u32) -> Vec<u8> {
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let scale = (tw as f64 / iw).max(th as f64 / ih);
    let nw = ((iw * scale).ceil() as u32).max(tw);
    let nh = ((ih * scale).ceil() as u32).max(th);
    let resized = image::imageops::resize(img, nw, nh, image::imageops::FilterType::Triangle);
    let ox = (nw - tw) / 2;
    let oy = (nh - th) / 2;
    let raw = resized.as_raw();
    // Artwork (posters, backdrops, stills) is opaque; drop alpha here instead of letting the
    // resize leave it at 254 and forcing a 4-byte/px RGBA upload.
    let mut out = Vec::with_capacity((tw * th * 3) as usize);
    for y in 0..th {
        let start = ((oy + y) * nw + ox) as usize * 4;
        for px in raw[start..start + tw as usize * 4].as_chunks::<4>().0 {
            out.extend_from_slice(&px[..3]);
        }
    }
    out
}

const PLATE_W_IMG: usize = 240;
const PLATE_H_IMG: usize = 360;
const SKY_W: usize = 1280;
const SKY_H: usize = 720;

/// Dominant vivid colour of an RGB image as a bright, readable interface accent: hue histogram
/// weighted by saturation and brightness, then normalised to a fixed HSV (vivid, value 1) so the
/// dark ink stays legible on it.
fn extract_accent(rgb: &[u8], w: usize, h: usize) -> Option<[f32; 4]> {
    let total = w * h;
    if total == 0 || rgb.len() < total * 3 {
        return None;
    }
    let stride = (total / 6000).max(1);
    let mut bins = [[0f32; 3]; 12];
    let mut weights = [0f32; 12];
    for idx in (0..total).step_by(stride) {
        let p = &rgb[idx * 3..idx * 3 + 3];
        let (r, g, b) = (
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
        );
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        if max < 0.15 {
            continue;
        }
        let delta = max - min;
        let sat = if max > 0.0 { delta / max } else { 0.0 };
        if sat < 0.18 {
            continue;
        }
        let hue = if delta <= 0.0 {
            0.0
        } else if max == r {
            (60.0 * ((g - b) / delta)).rem_euclid(360.0)
        } else if max == g {
            60.0 * ((b - r) / delta) + 120.0
        } else {
            60.0 * ((r - g) / delta) + 240.0
        };
        let bin = ((hue / 30.0).floor() as usize) % 12;
        let weight = sat * sat * max;
        bins[bin][0] += r * weight;
        bins[bin][1] += g * weight;
        bins[bin][2] += b * weight;
        weights[bin] += weight;
    }
    let (best, &weight) = weights
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    if weight <= 1e-4 {
        return None;
    }
    let avg = [
        bins[best][0] / weight,
        bins[best][1] / weight,
        bins[best][2] / weight,
    ];
    let max = avg[0].max(avg[1]).max(avg[2]).max(1e-4);
    let min = avg[0].min(avg[1]).min(avg[2]);
    let r = (avg[0] - min) / (max - min).max(1e-4);
    let g = (avg[1] - min) / (max - min).max(1e-4);
    let b = (avg[2] - min) / (max - min).max(1e-4);
    // Normalise to HSV with value 1 and a healthy saturation (0.62..0.86) so accents stay vivid
    // and readable on the dark glass.
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let hue = if d <= 0.0 {
        0.0
    } else if mx == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let sat = if mx > 0.0 {
        (d / mx).clamp(0.62, 0.86)
    } else {
        0.72
    };
    let val = 1.0f32;
    let c = val * sat;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = val - c;
    let (rr, gg, bb) = match (hue / 60.0).floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Some([rr + m, gg + m, bb + m, 1.0])
}

fn accent_of(id: &str) -> Option<[f32; 4]> {
    lock_art().accents.get(id).copied()
}

/// Pick the interface accent for the current page from the focused/selected title's extracted
/// artwork colour (default Dusk Fire when no title artwork is loaded).
pub fn prepare_accent(shared: &Shared, page: torbox_ui::Page, state: &State) {
    let accent = match page {
        torbox_ui::Page::Detail => {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            model
                .detail
                .meta
                .as_ref()
                .and_then(|meta| accent_of(&meta.id))
        }
        torbox_ui::Page::Movies | torbox_ui::Page::Series | torbox_ui::Page::Library => {
            state.sky_shown.as_deref().and_then(accent_of)
        }
        torbox_ui::Page::Search | torbox_ui::Page::SearchResults => {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let index = state
                .search_result
                .unwrap_or(0)
                .min(model.search_results.len().saturating_sub(1));
            model
                .search_results
                .get(index)
                .and_then(|item| accent_of(&item.id))
        }
        torbox_ui::Page::Home => None,
        _ => None,
    };
    set_accent(accent.unwrap_or(FIRE_DEFAULT));
}

fn build_plate(bytes: &[u8]) -> Option<(PlateArt, Option<[f32; 4]>)> {
    let img = decode_rgba(bytes)?;
    let full = cover_resize(&img, PLATE_W_IMG as u32, PLATE_H_IMG as u32);
    let accent = extract_accent(&full, PLATE_W_IMG, PLATE_H_IMG);
    Some((PlateArt { full }, accent))
}

/// 98th-percentile brightness (0..1) of an RGB backdrop behind the navigation words and the clock.
fn sky_peak(rgb: &[u8]) -> f32 {
    let mut histogram = [0u32; 256];
    let mut total = 0u32;
    for y in 53..101usize {
        for x in (40..667usize).chain(1133..1227) {
            let at = (y * SKY_W + x) * 3;
            let Some(px) = rgb.get(at..at + 3) else {
                continue;
            };
            let luma =
                (u32::from(px[0]) * 54 + u32::from(px[1]) * 183 + u32::from(px[2]) * 19) >> 8;
            histogram[luma as usize] += 1;
            total += 1;
        }
    }
    let mut above = total / 50;
    for (value, count) in histogram.iter().enumerate().rev() {
        if *count > above {
            return value as f32 / 255.0;
        }
        above -= count;
    }
    0.0
}

/// How much to darken the top of a picture so the line stays readable: only what it needs.
fn line_shade_alpha(peak: f32) -> f32 {
    if peak <= 0.0 {
        return 0.0;
    }
    (1.0 - 0.29 / peak).clamp(0.0, 0.70)
}

/// Darken the top of the picture `id`, drawn with brightness `tint`, behind the navigation line.
fn draw_line_shade(p: Painter, id: &str, tint: f32, alpha: f32) {
    let peak = lock_art().peaks.get(id).copied().unwrap_or(1.0);
    let a = line_shade_alpha(peak * tint) * alpha;
    if a <= 0.004 {
        return;
    }
    let ink = [0.020, 0.011, 0.024, a];
    p.rect(Rect::new(0.0, 0.0, W, 104.0), 0.0, ink, ink, 0.0);
    p.rect(
        Rect::new(0.0, 104.0, W, 96.0),
        0.0,
        ink,
        with_alpha(ink, 0.0),
        0.0,
    );
}

fn build_sky(bytes: &[u8]) -> Option<(Vec<u8>, Option<[f32; 4]>)> {
    let img = decode_rgba(bytes)?;
    let out = cover_resize(&img, SKY_W as u32, SKY_H as u32);
    let accent = extract_accent(&out, SKY_W, SKY_H);
    // No colour grade baked into the texture: grading happens as a draw tint (Detail 0.88 neutral,
    // Home 0.78/0.74/0.80) so OLED blacks stay black.
    Some((out, accent))
}

// ---------------------------------------------------------------------------------------------
// Pending artwork uploads (texture cache/residency lives in nuvio_render::TextureCache)
// ---------------------------------------------------------------------------------------------

/// Remove at most `budget` entries from a pending-art map; unlimited when `budget` is `usize::MAX`.
fn drain_bounded<K, V>(map: &mut HashMap<K, V>, budget: &mut usize) -> Vec<(K, V)>
where
    K: Eq + std::hash::Hash + Clone,
{
    if *budget == usize::MAX {
        return std::mem::take(map).into_iter().collect();
    }
    if *budget == 0 {
        return Vec::new();
    }
    let keys: Vec<K> = map.keys().take(*budget).cloned().collect();
    let mut out = Vec::with_capacity(keys.len());
    for key in keys {
        if let Some(value) = map.remove(&key) {
            out.push((key, value));
            *budget = budget.saturating_sub(1);
        }
    }
    out
}

/// Which control on the Detail sheet owns the arrows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DetailZone {
    Play,
    Restart,
    Library,
    Seasons,
    Episodes,
    SourcesButton,
    Sources,
}

/// Queue the title's poster and backdrop for the Detail hero/sheet.
pub fn queue_detail_art(shared: &Shared, meta: &Meta) {
    let preview = MetaPreview {
        id: meta.id.clone(),
        kind: meta.kind.clone(),
        name: meta.name.clone(),
        poster: meta.poster.clone(),
        poster_shape: meta.poster_shape,
        background: meta.background.clone(),
        logo: meta.logo.clone(),
        description: None,
        release_info: meta.release_info.clone(),
        released: meta.released.clone(),
        imdb_rating: meta.imdb_rating.clone(),
        genres: Vec::new(),
        runtime: meta.runtime.clone(),
    };
    queue_posters(shared.clone(), vec![preview.clone()]);
    if let Some(logo) = meta.logo.as_deref().filter(|url| !url.trim().is_empty()) {
        queue_logo(shared, meta.id.clone(), logo.to_owned());
    }
    queue_sky(shared, meta.id.clone(), background_url(&preview));
}

const STILL_W: usize = 324;
const STILL_H: usize = 182;

fn build_still(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = decode_rgba(bytes)?;
    Some(cover_resize(&img, STILL_W as u32, STILL_H as u32))
}

/// Queue visible episode stills (one worker; pending ids claimed synchronously).
pub fn queue_stills(shared: &Shared, jobs: Vec<(String, String)>) {
    let mut accepted: Vec<(String, String)> = Vec::new();
    {
        let mut store = lock_art();
        for (id, url) in jobs {
            if url.trim().is_empty() {
                continue;
            }
            if store.stills.contains_key(&id)
                || store.uploaded_stills.contains(&id)
                || store.pending_stills.contains(&id)
                || store.failed_stills.contains(&id)
            {
                continue;
            }
            store.pending_stills.insert(id.clone());
            accepted.push((id, url));
        }
    }
    if accepted.is_empty() {
        return;
    }
    // A newer focus/window supersedes older queued stills; stale jobs are dropped when popped.
    let epoch = STILL_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let shared_worker = shared.clone();
    spawn_asset_workers(accepted, move |id, url| {
        if STILL_EPOCH.load(std::sync::atomic::Ordering::Relaxed) != epoch {
            lock_art().pending_stills.remove(&id);
            return;
        }
        let result = fetch_bytes(&url).and_then(|bytes| build_still(&bytes));
        {
            let mut store = lock_art();
            store.pending_stills.remove(&id);
            match result {
                Some(rgba) => {
                    store.stills.insert(id, rgba);
                }
                None => {
                    store.failed_stills.insert(id);
                }
            }
        }
        torbox_ui::notify_changed(&shared_worker);
    });
}

fn queue_logo(shared: &Shared, id: String, url: String) {
    {
        let mut store = lock_art();
        if store.logos.contains_key(&id)
            || store.uploaded_logos.contains(&id)
            || store.pending_logos.contains(&id)
            || store.failed_logos.contains(&id)
        {
            return;
        }
        store.pending_logos.insert(id.clone());
    }
    let shared = shared.clone();
    spawn_asset_workers(vec![(id, url)], move |id, url| {
        let result = fetch_bytes(&url).and_then(|bytes| build_logo(&bytes));
        {
            let mut store = lock_art();
            store.pending_logos.remove(&id);
            match result {
                Some(art) => {
                    store.logos.insert(id, art);
                }
                None => {
                    store.failed_logos.insert(id);
                }
            }
        }
        torbox_ui::notify_changed(&shared);
    });
}

fn logo_is_pending(id: &str) -> bool {
    let store = lock_art();
    store.pending_logos.contains(id)
}

fn logo_failed(id: &str) -> bool {
    lock_art().failed_logos.contains(id)
}

const CREAM_RGB: [f32; 3] = [1.0, 0.953, 0.886];

fn build_logo(bytes: &[u8]) -> Option<LogoArt> {
    let img = decode_rgba(bytes)?;
    let (iw, ih) = (img.width() as usize, img.height() as usize);
    if iw == 0 || ih == 0 {
        return None;
    }
    let raw = img.as_raw();
    // A poster/photo has no transparent pixels: reject it.
    if !raw.as_chunks::<4>().0.iter().any(|px| px[3] < 250) {
        return None;
    }
    let mut min_x = iw;
    let mut min_y = ih;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    for y in 0..ih {
        for x in 0..iw {
            let a = raw[(y * iw + x) * 4 + 3];
            if a > 24 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x < min_x || max_y < min_y {
        return None;
    }
    let tw = max_x - min_x + 1;
    let th = max_y - min_y + 1;
    if tw < 40 || th < 12 {
        return None;
    }
    let scale = (420.0 / tw as f32).min(150.0 / th as f32).min(1.0);
    let nw = ((tw as f32 * scale).round() as u32).max(1);
    let nh = ((th as f32 * scale).round() as u32).max(1);
    // Copy the cropped region as premultiplied RGBA and resize.
    let mut cropped = image::RgbaImage::new(tw as u32, th as u32);
    for y in 0..th {
        for x in 0..tw {
            let px = &raw[((min_y + y) * iw + (min_x + x)) * 4..][..4];
            let a = px[3] as f32 / 255.0;
            let p = image::Rgba([
                (px[0] as f32 * a).round() as u8,
                (px[1] as f32 * a).round() as u8,
                (px[2] as f32 * a).round() as u8,
                px[3],
            ]);
            cropped.put_pixel(x as u32, y as u32, p);
        }
    }
    let resized = image::imageops::resize(&cropped, nw, nh, image::imageops::FilterType::Triangle);
    let mut out = resized.into_raw();
    // Divide premultiplied alpha back out (Painter::tex expects straight alpha).
    for px in out.as_chunks_mut::<4>().0 {
        let a = px[3] as f32 / 255.0;
        if a > 0.0 {
            px[0] = (px[0] as f32 / a).round().clamp(0.0, 255.0) as u8;
            px[1] = (px[1] as f32 / a).round().clamp(0.0, 255.0) as u8;
            px[2] = (px[2] as f32 / a).round().clamp(0.0, 255.0) as u8;
        }
    }
    // Too dark to read? Recolour CREAM keeping its alpha.
    let mut lums: Vec<f32> = Vec::new();
    for px in out.as_chunks::<4>().0 {
        if px[3] > 32 {
            lums.push(
                (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32) / 255.0,
            );
        }
    }
    if !lums.is_empty() {
        lums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p80 = lums[(lums.len() * 80 / 100).min(lums.len() - 1)];
        if p80 < 0.12 {
            for px in out.as_chunks_mut::<4>().0 {
                px[0] = (CREAM_RGB[0] * 255.0).round() as u8;
                px[1] = (CREAM_RGB[1] * 255.0).round() as u8;
                px[2] = (CREAM_RGB[2] * 255.0).round() as u8;
            }
        }
    }
    Some(LogoArt {
        w: nw,
        h: nh,
        rgba: out,
    })
}

/// Uploads the Lamplight textures. Call once after the GL context exists.
pub fn init() {}

/// Hit rectangles recorded by the latest Detail draw so pointer hover/click uses the exact drawn
/// geometry (button row, tabs, episode rail, open source list).
#[derive(Clone, Default)]
struct DetailHits {
    play: Option<Rect>,
    library: Option<Rect>,
    restart: Option<Rect>,
    source: Option<Rect>,
    seasons: Vec<(usize, Rect)>,
    episodes: Vec<(usize, Rect)>,
    sources: Vec<(usize, Rect)>,
    source_panel: Option<Rect>,
}

/// Which poster the remote is on, which it left, and when: the old one dims as the new one lights.
#[derive(Default)]
struct BrowseLight {
    at: Option<(u8, usize)>,
    from: Option<usize>,
    changed_ms: u32,
    /// When a list replaced the loading tiles, for the posters' fade up.
    list_ms: Option<u32>,
}

impl BrowseLight {
    const IN_MS: u32 = 120;
    const OUT_MS: u32 = 160;
    const RING_MS: u32 = 140;

    /// Record the focused poster. Returns true when it changed.
    fn focus(&mut self, tag: u8, selected: usize, now: u32) -> bool {
        let Some((old_tag, old)) = self.at.replace((tag, selected)) else {
            return true;
        };
        if (old_tag, old) == (tag, selected) {
            return false;
        }
        // While a key is held only the newest poster is lit.
        let held = now.wrapping_sub(self.changed_ms) < Self::OUT_MS;
        self.from = (old_tag == tag && !held).then_some(old);
        self.changed_ms = now;
        true
    }

    fn part(&self, now: u32, ms: u32) -> f32 {
        if self.from.is_none() || crate::prefs::motion_mode().reduced() {
            return 1.0;
        }
        crate::motion::glide(now, self.changed_ms, ms)
    }

    /// How much of its full colour poster `idx` shows.
    fn light(&self, idx: usize, selected: usize, now: u32) -> f32 {
        if idx == selected {
            self.part(now, Self::IN_MS)
        } else if self.from == Some(idx) {
            1.0 - self.part(now, Self::OUT_MS)
        } else {
            0.0
        }
    }

    fn list_alpha(&self, now: u32) -> f32 {
        match self.list_ms {
            Some(start) if !crate::prefs::motion_mode().reduced() => {
                crate::motion::glide(now, start, Self::OUT_MS)
            }
            _ => 1.0,
        }
    }

    fn moving(&self, now: u32) -> bool {
        let running = |start: u32| now.wrapping_sub(start) < Self::OUT_MS + 34;
        (self.from.is_some() && running(self.changed_ms)) || self.list_ms.is_some_and(running)
    }
}

/// Motion state of the navigation line (docs/reimagine/TOPBAR-GRID-REDESIGN.md, sections 3 and 6).
struct NavLine {
    /// 0 folded to the page's name, 1 showing all six words.
    open: f32,
    /// Strength of the orange pill.
    warm: f32,
    /// x of the current page's word.
    name: nuvio_ui::Spring,
    pill: nuvio_ui::Spring,
    pill_w: nuvio_ui::Spring,
    /// Open, warm, name x, pill centre, pill width the line is heading for.
    goal: [f32; 5],
    active: usize,
    /// The word the pill is on, or was on last.
    word: usize,
    last_ms: u32,
    opened_ms: u32,
    started: bool,
}

impl Default for NavLine {
    fn default() -> Self {
        Self {
            open: 0.0,
            warm: 0.0,
            name: nuvio_ui::Spring::at(LINE_X),
            pill: nuvio_ui::Spring::at(0.0),
            pill_w: nuvio_ui::Spring::at(0.0),
            goal: [0.0; 5],
            active: 0,
            word: 0,
            last_ms: 0,
            opened_ms: 0,
            started: false,
        }
    }
}

impl NavLine {
    fn moving(&self) -> bool {
        let off = |s: &nuvio_ui::Spring, goal: f32| s.pos != goal || s.vel != 0.0;
        self.open != self.goal[0]
            || self.warm != self.goal[1]
            || off(&self.name, self.goal[2])
            || off(&self.pill, self.goal[3])
            || off(&self.pill_w, self.goal[4])
    }

    fn snap(&mut self) {
        self.open = self.goal[0];
        self.warm = self.goal[1];
        self.name.jump(self.goal[2]);
        self.pill.jump(self.goal[3]);
        self.pill_w.jump(self.goal[4]);
    }

    fn step(
        &mut self,
        layout: &[(f32, f32)],
        active: usize,
        focused: Option<usize>,
        home: bool,
        now: u32,
    ) {
        // A line at rest may not have been drawn for minutes: its first step is one frame long.
        let dt_ms = if self.moving() {
            now.wrapping_sub(self.last_ms).min(50)
        } else {
            16
        } as f32;
        self.last_ms = now;
        let word_x = layout[active].0 + LINE_PAD;
        if self.active != active {
            self.active = active;
            self.name
                .jump(if self.open > 0.0 { word_x } else { LINE_X });
        }
        let was_warm = self.goal[1] > 0.0;
        if let Some(index) = focused {
            self.word = index;
            if !was_warm {
                self.opened_ms = now;
            }
        }
        let open = home || focused.is_some();
        let (x, w) = layout[self.word];
        self.goal = [
            f32::from(u8::from(open)),
            f32::from(u8::from(focused.is_some())),
            if open { word_x } else { LINE_X },
            x + w * 0.5,
            w,
        ];
        if !self.started || crate::prefs::motion_mode().reduced() {
            self.started = true;
            self.snap();
            return;
        }
        let toward = |from: f32, goal: f32, up_ms: f32, down_ms: f32| {
            if goal > from {
                (from + dt_ms / up_ms).min(goal)
            } else {
                (from - dt_ms / down_ms).max(goal)
            }
        };
        self.open = toward(self.open, self.goal[0], 150.0, 90.0);
        self.warm = toward(self.warm, self.goal[1], 90.0, 120.0);
        let dt = dt_ms / 1000.0;
        let spec = crate::motion::PILL;
        let goals = [self.goal[2], self.goal[3], self.goal[4]];
        for (spring, goal) in [&mut self.name, &mut self.pill, &mut self.pill_w]
            .into_iter()
            .zip(goals)
        {
            spring.step_zeta(goal, spec.k, spec.zeta, dt);
            let _ = spring.land_if_still(goal, dt);
        }
        if !was_warm {
            // The pill appears where it is needed; it only glides between words.
            self.pill.jump(self.goal[3]);
            self.pill_w.jump(self.goal[4]);
        }
    }
}

pub struct State {
    now_ms: u32,
    initialized: bool,
    row: usize,
    row_focus: [usize; 6],
    bar_focus: Option<usize>,
    focus_changed_ms: u32,
    /// Home resting-poster strip slide offset (px); springs to 0 after focus moves.
    strip: nuvio_ui::Spring,
    strip_last_ms: u32,
    grid_scroll: nuvio_ui::Spring,
    grid_last_ms: u32,
    grid_last: Option<(u8, usize)>,
    season_pill: nuvio_ui::Spring,
    season_pill_w: nuvio_ui::Spring,
    season_pill_target: Option<(f32, f32)>,
    season_pill_ms: u32,
    sky_shown: Option<String>,
    sky_target: Option<String>,
    /// 0 idle, 1 fading old sky out to black, 2 fading new sky in from black, 3 recovering.
    sky_phase: u8,
    sky_phase_start_ms: u32,
    sky_alpha: f32,
    sky_recover_from: f32,
    was_animating: bool,
    art: nuvio_render::TextureCache,
    library_focus: usize,
    library_filter_focus: bool,
    library_just_added: bool,
    detail_hits: DetailHits,
    search_result: Option<usize>,
    detail_key: Option<(String, String)>,
    detail_zone: DetailZone,
    detail_source: usize,
    detail_season: usize,
    detail_episode: usize,
    season_memory: HashMap<u32, usize>,
    detail_sources_open: bool,
    detail_quality: Option<String>,
    failed_clear_ms: u32,
    detail_sources_ms: u32,
    library_pop_ms: Option<u32>,
    detail_press: Option<(DetailZone, u32)>,
    detail_video_id: Option<String>,
    logo_wait_start: Option<u32>,
    catalog_focus: [usize; 2],
    splash_start: Option<u32>,
    splash_release: Option<u32>,
    splash_done: bool,
    splash_tex: Option<u32>,
    splash_t: u32,
    splash_last: Option<u32>,
    line: NavLine,
    /// Poster focus light on Movies, Series and Library.
    browse: BrowseLight,
    /// Last hover anchor (row, x) so a poster sliding under a resting cursor cannot steal focus.
    hover_anchor: Option<(usize, f32)>,
    /// Browse filter row focus (Movies/Series): index into `torbox_ui::catalog_filters`.
    catalog_filter_focus: Option<usize>,
    /// When the catalog page began waiting for an empty list.
    catalog_loading_since: Option<u32>,
    /// Settings page focus: section column, row in the right pane, or the left section list.
    settings_section: usize,
    settings_row: usize,
    settings_on_sections: bool,
    /// Home top-bar Back asks "Leave Nuvio?" before exiting.
    leave_confirm: bool,
    leave_leave: bool,
    clear_confirm: bool,
    clear_yes: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            now_ms: 0,
            initialized: false,
            row: 0,
            row_focus: [0; 6],
            bar_focus: None,
            focus_changed_ms: 0,
            strip: nuvio_ui::Spring::at(0.0),
            strip_last_ms: 0,
            grid_scroll: nuvio_ui::Spring::at(0.0),
            grid_last_ms: 0,
            grid_last: None,
            season_pill: nuvio_ui::Spring::at(0.0),
            season_pill_w: nuvio_ui::Spring::at(0.0),
            season_pill_target: None,
            season_pill_ms: 0,
            sky_shown: None,
            sky_target: None,
            sky_phase: 0,
            sky_phase_start_ms: 0,
            sky_alpha: 1.0,
            sky_recover_from: 1.0,
            was_animating: false,
            art: nuvio_render::TextureCache::new(),
            library_focus: 0,
            library_filter_focus: false,
            library_just_added: false,
            detail_hits: DetailHits::default(),
            search_result: None,
            detail_key: None,
            detail_zone: DetailZone::Play,
            detail_source: 0,
            detail_season: 0,
            detail_episode: 0,
            season_memory: HashMap::new(),
            detail_sources_open: false,
            detail_quality: None,
            failed_clear_ms: 0,
            detail_sources_ms: 0,
            library_pop_ms: None,
            detail_press: None,
            detail_video_id: None,
            logo_wait_start: None,
            catalog_focus: [0, 0],
            splash_start: None,
            splash_release: None,
            splash_done: false,
            splash_tex: None,
            splash_t: 0,
            splash_last: None,
            line: NavLine::default(),
            browse: BrowseLight::default(),
            hover_anchor: None,
            catalog_filter_focus: None,
            catalog_loading_since: None,
            settings_section: 0,
            settings_row: 0,
            settings_on_sections: false,
            leave_confirm: false,
            leave_leave: false,
            clear_confirm: false,
            clear_yes: false,
        }
    }
}

impl State {
    /// Keep the GPU texture caches bounded: evict least-recently-used titles and make them
    /// eligible for re-queueing on a later visit. Residency/texture policy lives in nuvio_render.
    pub fn trim_caches(&mut self) {
        let evicted = self
            .art
            .trim(self.sky_shown.as_deref(), self.sky_target.as_deref());
        if evicted.plates.is_empty()
            && evicted.skies.is_empty()
            && evicted.stills.is_empty()
            && evicted.logos.is_empty()
        {
            return;
        }
        let mut store = lock_art();
        for id in &evicted.plates {
            store.uploaded_plates.remove(id);
        }
        for id in &evicted.skies {
            store.uploaded_skies.remove(id);
        }
        for id in &evicted.stills {
            store.uploaded_stills.remove(id);
        }
        for id in &evicted.logos {
            store.uploaded_logos.remove(id);
        }
    }

    /// Pointer click on the settings section column; returns true when a section was hit.
    pub fn pointer_settings_section(&mut self, index: usize) -> bool {
        if index < 5 {
            self.settings_section = index;
            self.settings_row = 0;
            self.settings_on_sections = false;
            true
        } else {
            false
        }
    }

    /// Pointer click on a settings row: moves focus there and runs its action.
    pub fn pointer_settings_row(&mut self, shared: &Shared, _x: f32, y: f32) {
        let sections = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            crate::torbox_ui::settings_sections(&model)
        };
        let section = self.settings_section.min(sections.len().saturating_sub(1));
        if section >= 3 && section == 3 && y < BODY_Y + 128.0 {
            return;
        }
        let y0 = BODY_Y + if section == 3 { 128.0 } else { 0.0 };
        if y < y0 {
            return;
        }
        let slot = ((y - y0) / 82.0).floor() as usize;
        let Some((_, rows)) = sections.get(section) else {
            return;
        };
        if slot < rows.len() && y - y0 - slot as f32 * 82.0 <= 72.0 {
            self.settings_row = slot;
            self.settings_on_sections = false;
            crate::torbox_ui::on_action(shared, rows[slot].0 as u32);
        }
    }

    pub fn leave_confirm(&self) -> bool {
        self.leave_confirm
    }

    pub fn set_leave_confirm(&mut self, value: bool) {
        self.leave_confirm = value;
        if value {
            self.leave_leave = false;
        }
    }

    pub fn clear_confirm(&self) -> bool {
        self.clear_confirm
    }

    pub fn clear_yes(&self) -> bool {
        self.clear_yes
    }

    pub fn set_clear_confirm(&mut self, value: bool) {
        self.clear_confirm = value;
        if value {
            self.clear_yes = false;
        }
    }

    pub fn set_clear_yes(&mut self, value: bool) {
        self.clear_yes = value;
    }

    pub fn leave_leave(&self) -> bool {
        self.leave_leave
    }

    pub fn set_leave_leave(&mut self, value: bool) {
        self.leave_leave = value;
    }

    pub fn settings_cursor(&self) -> (usize, usize, bool) {
        (
            self.settings_section,
            self.settings_row,
            self.settings_on_sections,
        )
    }

    pub fn move_settings(&mut self, shared: &Shared, key: nuvio_machine::machine::Key) -> bool {
        use nuvio_machine::machine::Key;
        let sections = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            crate::torbox_ui::settings_sections(&model)
        };
        let count = sections.len();
        if count == 0 {
            return false;
        }
        self.settings_section = self.settings_section.min(count - 1);
        if self.settings_on_sections {
            match key {
                Key::Up => {
                    if self.settings_section == 0 {
                        return false;
                    }
                    self.settings_section -= 1;
                    self.settings_row = 0;
                    true
                }
                Key::Down => {
                    self.settings_section = (self.settings_section + 1).min(count - 1);
                    self.settings_row = 0;
                    true
                }
                Key::Right | Key::Ok => {
                    if sections[self.settings_section].1.is_empty() {
                        return false;
                    }
                    self.settings_on_sections = false;
                    self.settings_row = 0;
                    true
                }
                _ => false,
            }
        } else {
            let rows = sections[self.settings_section].1.len();
            match key {
                Key::Up => {
                    if rows == 0 {
                        self.settings_on_sections = true;
                        return true;
                    }
                    if self.settings_row == 0 {
                        self.settings_on_sections = true;
                        return true;
                    }
                    self.settings_row -= 1;
                    true
                }
                Key::Down => {
                    if self.settings_row + 1 < rows {
                        self.settings_row += 1;
                        true
                    } else {
                        false
                    }
                }
                Key::Left => {
                    self.settings_on_sections = true;
                    true
                }
                _ => false,
            }
        }
    }

    /// Where the remote last was on Movies (0) or Series (1).
    pub fn catalog_position(&self, page: usize) -> usize {
        self.catalog_focus[page]
    }

    pub fn catalog_filter_focus(&self) -> Option<usize> {
        self.catalog_filter_focus
    }

    pub fn set_catalog_filter_focus(&mut self, value: Option<usize>) {
        self.catalog_filter_focus = value;
    }

    pub fn focus(&self) -> usize {
        self.row_focus[self.row.min(5)]
    }

    pub fn row(&self) -> usize {
        self.row
    }

    /// Release the launch splash on the first key. The key's own timestamp is ignored: the clock
    /// is stored at the last tick (`self.now_ms`), so a key newer than the last tick cannot make
    /// the exit elapsed time wrap.
    pub fn skip_splash(&mut self, _now: u32) {
        if !self.splash_done && self.splash_release.is_none() {
            self.splash_release = Some(self.now_ms);
        }
    }

    /// True until the launch splash (and its exit) has finished; keys are consumed meanwhile.
    pub fn splash_active(&self) -> bool {
        !self.splash_done
    }

    /// Word of the navigation line under the pointer. Folded, the page's name stands for the line.
    pub fn pointer_line(&self, x: f32, y: f32, active: usize, home: bool) -> Option<usize> {
        if !(36.0..=108.0).contains(&y) {
            return None;
        }
        if home || self.bar_focus.is_some() {
            return nav_pill_layout()
                .iter()
                .position(|&(px, pw)| (px..px + pw).contains(&x));
        }
        let name_w = text_width(NAV_LABELS[active], LINE_SIZE, FACE_BOLD);
        let end = LINE_X + name_w + LINE_CHEVRON_GAP + LINE_CHEVRON + 20.0;
        (74.0..=end).contains(&x).then_some(active)
    }

    /// The line has only just opened, so a click still belongs to the folded name it grew from.
    pub fn line_just_opened(&self) -> bool {
        self.bar_focus.is_some() && self.now_ms.wrapping_sub(self.line.opened_ms) < 400
    }

    /// Home hover/pick: top bar pill first, then the focused open card and the resting posters.
    /// Returns true when the pointer is over a title card (so a click opens it).
    pub fn pointer_home(&mut self, shared: &Shared, x: f32, y: f32) -> bool {
        if let Some(index) = self.pointer_line(x, y, 0, true) {
            self.bar_focus = Some(index);
            return false;
        }
        if (36.0..=108.0).contains(&y) && self.bar_focus.is_some() {
            self.bar_focus = None;
            return false;
        }
        if !(588.0..=912.0).contains(&y) {
            self.hover_anchor = None;
            return false;
        }
        self.bar_focus = None;
        let row = self.row.min(5);
        if self.hover_anchor.is_some_and(|(r, _)| r != row) {
            self.hover_anchor = None;
        }
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.ensure_init(&model);
        let items = row_items(&model, self.row);
        if items.is_empty() {
            return false;
        }
        if (96.0..=816.0).contains(&x) {
            return true;
        }
        let focus = self.row_focus[self.row.min(5)].min(items.len().saturating_sub(1));
        let mut rank = 0usize;
        for (i, _) in items.iter().enumerate() {
            if i <= focus {
                continue;
            }
            let px = 852.0 + rank as f32 * 252.0;
            if px >= W {
                break;
            }
            if (px..px + 216.0).contains(&x) {
                // After a focus change the row slides under a still cursor: require the pointer to
                // travel past a small slop before another hover can move focus again.
                if let Some((r, anchor_x)) = self.hover_anchor {
                    if r == row && (x - anchor_x).abs() < 24.0 {
                        return i == focus;
                    }
                }
                let previous = self.row_focus[self.row.min(5)];
                self.row_focus[self.row.min(5)] = i;
                self.hover_anchor = Some((row, x));
                self.focus_changed_ms = self.now_ms;
                self.kick_strip(i as i32 - previous as i32, self.now_ms);
                return true;
            }
            rank += 1;
        }
        false
    }

    /// Pointer hover/click on Detail: move focus to whatever control is under `(x, y)` without
    /// starting lookups. Returns true when a focusable control was hit.
    pub fn pointer_detail(&mut self, shared: &Shared, x: f32, y: f32) -> bool {
        let hits = self.detail_hits.clone();
        // Clicking outside the open source list closes it.
        if self.detail_sources_open {
            if let Some(panel) = hits.source_panel {
                if !panel.contains(x, y) {
                    self.detail_sources_open = false;
                    self.detail_zone = DetailZone::SourcesButton;
                    self.detail_hits.source_panel = None;
                    self.detail_hits.sources.clear();
                    return false;
                }
            }
        }
        for (idx, r) in &hits.sources {
            if r.contains(x, y) {
                self.bar_focus = None;
                self.detail_zone = DetailZone::Sources;
                self.detail_source = *idx;
                return true;
            }
        }
        if let Some(r) = hits.play {
            if r.contains(x, y) {
                self.bar_focus = None;
                self.detail_zone = DetailZone::Play;
                return true;
            }
        }
        if let Some(r) = hits.library {
            if r.contains(x, y) {
                self.bar_focus = None;
                self.library_just_added = false;
                self.detail_zone = DetailZone::Library;
                return true;
            }
        }
        if let Some(r) = hits.restart {
            if r.contains(x, y) {
                self.bar_focus = None;
                self.detail_zone = DetailZone::Restart;
                return true;
            }
        }
        if let Some(r) = hits.source {
            if r.contains(x, y) {
                self.bar_focus = None;
                self.detail_zone = DetailZone::SourcesButton;
                return true;
            }
        }
        for (pos, r) in &hits.episodes {
            if r.contains(x, y) {
                let (meta, seasons) = {
                    let model = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    (model.detail.meta.clone(), model.detail.seasons.clone())
                };
                if let Some(meta) = meta {
                    if let Some(season) = seasons.get(self.detail_season) {
                        if let Some(&video_idx) = season.episodes.get(*pos) {
                            if let Some(video) = meta.videos.get(video_idx) {
                                self.bar_focus = None;
                                self.detail_zone = DetailZone::Episodes;
                                self.season_memory.insert(season.number, *pos);
                                self.detail_episode = *pos;
                                self.detail_video_id = Some(video.id.clone());
                                return true;
                            }
                        }
                    }
                }
                return false;
            }
        }
        for (idx, r) in &hits.seasons {
            if r.contains(x, y) {
                let (meta, seasons) = {
                    let model = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    (model.detail.meta.clone(), model.detail.seasons.clone())
                };
                if let Some(meta) = meta {
                    if seasons.get(*idx).is_some() {
                        self.remember_season(&seasons);
                        self.restore_season(&meta, &seasons, *idx);
                        self.bar_focus = None;
                        self.detail_zone = DetailZone::Seasons;
                        return true;
                    }
                }
                return false;
            }
        }
        false
    }

    /// Which catalog item is under `(x, y)` in the two visible rows of the Movies/Series grid.
    pub fn pointer_catalog_item(
        &self,
        shared: &Shared,
        kind: &str,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let len = model.catalog.items.len();
        if len == 0 {
            return None;
        }
        let selected = if kind == "series" {
            self.catalog_focus[1]
        } else {
            self.catalog_focus[0]
        }
        .min(len - 1);
        let grid = crate::components::Grid::BROWSE;
        let start_row = grid.start_row(selected, len);
        grid.at(x, y, start_row, len)
    }

    /// Which saved title is under `(x, y)` in the two visible rows of the Library grid.
    pub fn pointer_library_item(&self, shared: &Shared, x: f32, y: f32) -> Option<usize> {
        let len = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            crate::torbox_ui::library_filtered_indices(&model).len()
        };
        if len == 0 {
            return None;
        }
        let selected = self.library_focus.min(len - 1);
        let grid = crate::components::Grid::LIBRARY;
        let start_row = grid.start_row(selected, len);
        grid.at(x, y, start_row, len)
    }

    pub fn set_now(&mut self, now: u32) {
        self.now_ms = now;
    }

    pub fn bar_focus(&self) -> Option<usize> {
        self.bar_focus
    }

    pub fn set_bar_focus(&mut self, index: Option<usize>) {
        self.bar_focus = index;
    }

    pub fn library_filter_focus(&self) -> bool {
        self.library_filter_focus
    }

    pub fn set_library_filter_focus(&mut self, value: bool) {
        self.library_filter_focus = value;
    }

    pub fn search_result(&self) -> Option<usize> {
        self.search_result
    }

    pub fn set_search_result(&mut self, index: Option<usize>) {
        self.search_result = index;
    }

    pub fn detail_zone(&self) -> DetailZone {
        self.detail_zone
    }

    pub fn detail_source(&self) -> usize {
        self.detail_source
    }

    pub fn detail_sources_open(&self) -> bool {
        self.detail_sources_open
    }

    pub fn set_detail_zone(&mut self, zone: DetailZone) {
        if zone != DetailZone::Library {
            self.library_just_added = false;
        }
        self.detail_zone = zone;
    }

    pub fn mark_library_just_added(&mut self, saved: bool) {
        self.library_just_added = saved;
        self.library_pop_ms = saved.then_some(self.now_ms);
    }

    pub fn press_detail(&mut self, zone: DetailZone) {
        self.detail_press = Some((zone, self.now_ms));
    }

    /// True while a Detail micro-animation still needs redraw ticks.
    pub fn detail_animating(&self, now: u32) -> bool {
        let sources = self.detail_sources_open
            && now.wrapping_sub(self.detail_sources_ms) < crate::motion::SOURCE_LIST_MS;
        let pop = self
            .library_pop_ms
            .is_some_and(|start| now.wrapping_sub(start) < crate::motion::BOOKMARK_POP_MS);
        let press = self
            .detail_press
            .is_some_and(|(_, start)| now.wrapping_sub(start) < crate::motion::PRESS_MS);
        sources || pop || press
    }

    /// Fresh detail visit: always land on Play with the source list closed.
    pub fn reset_detail_focus(&mut self) {
        self.detail_zone = DetailZone::Play;
        self.detail_sources_open = false;
        self.detail_source = 0;
        self.detail_quality = None;
        self.library_just_added = false;
        self.library_pop_ms = None;
        self.detail_press = None;
        self.season_pill_target = None;
    }

    pub fn set_detail_source(&mut self, index: usize) {
        self.detail_source = index;
    }

    pub fn detail_quality(&self) -> Option<&str> {
        self.detail_quality.as_deref()
    }

    pub fn set_detail_quality(&mut self, quality: Option<String>) {
        self.detail_quality = quality;
    }

    pub fn set_detail_sources_open(&mut self, open: bool) {
        if open && !self.detail_sources_open {
            self.detail_sources_ms = self.now_ms;
        }
        self.detail_sources_open = open;
    }

    /// Reset focus and season state when a different title opens. Returns true on change.
    pub fn ensure_detail(&mut self, kind: &str, id: &str) -> bool {
        let key = (kind.to_owned(), id.to_owned());
        if self.detail_key.as_ref() != Some(&key) {
            self.detail_key = Some(key);
            self.detail_zone = DetailZone::Play;
            self.detail_source = 0;
            self.detail_season = 0;
            self.detail_episode = 0;
            self.season_memory.clear();
            self.detail_sources_open = false;
            self.detail_sources_ms = 0;
            self.detail_video_id = None;
            self.logo_wait_start = None;
            self.detail_hits = DetailHits::default();
            self.library_just_added = false;
            self.library_pop_ms = None;
            self.detail_press = None;
            self.season_pill_target = None;
            true
        } else {
            false
        }
    }

    fn remember_season(&mut self, seasons: &[torbox_ui::SeasonIndex]) {
        if let Some(season) = seasons.get(self.detail_season) {
            self.season_memory
                .insert(season.number, self.detail_episode);
        }
    }

    fn restore_season(&mut self, meta: &Meta, seasons: &[torbox_ui::SeasonIndex], index: usize) {
        let Some(season) = seasons.get(index) else {
            return;
        };
        self.detail_season = index;
        if let Some(&pos) = self.season_memory.get(&season.number) {
            self.detail_episode = pos.min(season.episodes.len().saturating_sub(1));
            return;
        }
        // First visit to this season: first unwatched episode, else its first.
        let mut chosen = 0usize;
        for (pos, &video_idx) in season.episodes.iter().enumerate() {
            if let Some(video) = meta.videos.get(video_idx) {
                let finished = crate::history::episode_progress(&meta.id, &video.id)
                    .is_some_and(|progress| progress.finished);
                if !finished {
                    chosen = pos;
                    break;
                }
            }
        }
        self.detail_episode = chosen;
    }

    /// Locate a video id in the season index, remembering the season's position.
    pub fn locate_video(
        &mut self,
        meta: &Meta,
        seasons: &[torbox_ui::SeasonIndex],
        video_id: &str,
    ) {
        if let Some((si, ei)) = torbox_ui::season_index_of(seasons, video_id, meta) {
            if let Some(season) = seasons.get(si) {
                self.season_memory.insert(season.number, ei);
            }
            self.detail_season = si;
            self.detail_episode = ei;
            self.detail_video_id = Some(video_id.to_owned());
        }
    }

    /// The actual index into `Meta.videos` of the episode shown in the rail.
    pub fn selected_video_index(
        &self,
        meta: &Meta,
        seasons: &[torbox_ui::SeasonIndex],
    ) -> Option<usize> {
        let season = seasons.get(self.detail_season)?;
        let pos = self
            .detail_episode
            .min(season.episodes.len().saturating_sub(1));
        season
            .episodes
            .get(pos)
            .copied()
            .filter(|idx| *idx < meta.videos.len())
    }

    /// Move the season tab; does not change Play's episode until the rail is entered.
    pub fn move_season(
        &mut self,
        delta: i32,
        meta: &Meta,
        seasons: &[torbox_ui::SeasonIndex],
    ) -> bool {
        if seasons.len() < 2 {
            return false;
        }
        let next = (self.detail_season as i32 + delta).clamp(0, seasons.len() as i32 - 1) as usize;
        if next == self.detail_season {
            return false;
        }
        self.remember_season(seasons);
        self.restore_season(meta, seasons, next);
        true
    }

    /// Move the episode highlight inside the current season (no wrap across seasons).
    pub fn move_episode(
        &mut self,
        delta: i32,
        meta: &Meta,
        seasons: &[torbox_ui::SeasonIndex],
    ) -> bool {
        let Some(season) = seasons.get(self.detail_season) else {
            return false;
        };
        let len = season.episodes.len();
        if len == 0 {
            return false;
        }
        let current = self.detail_episode.min(len - 1);
        let next = (current as i32 + delta).clamp(0, len as i32 - 1) as usize;
        if next == current {
            return false;
        }
        self.detail_episode = next;
        self.season_memory.insert(season.number, next);
        if let Some(&idx) = season.episodes.get(next) {
            if let Some(video) = meta.videos.get(idx) {
                self.detail_video_id = Some(video.id.clone());
            }
        }
        true
    }

    /// For fast held-key seeks on long seasons (five at a time after repeats).
    pub fn move_episode_fast(
        &mut self,
        delta: i32,
        meta: &Meta,
        seasons: &[torbox_ui::SeasonIndex],
    ) -> bool {
        let Some(season) = seasons.get(self.detail_season) else {
            return false;
        };
        let len = season.episodes.len();
        if len == 0 {
            return false;
        }
        let current = self.detail_episode.min(len - 1);
        let next = (current as i32 + delta * 5).clamp(0, len as i32 - 1) as usize;
        if next == current {
            return false;
        }
        self.detail_episode = next;
        self.season_memory.insert(season.number, next);
        if let Some(&idx) = season.episodes.get(next) {
            if let Some(video) = meta.videos.get(idx) {
                self.detail_video_id = Some(video.id.clone());
            }
        }
        true
    }

    pub fn move_bar(&mut self, delta: i32) -> bool {
        let Some(index) = self.bar_focus else {
            return false;
        };
        let next = (index as i32 + delta).clamp(0, NAV_LABELS.len() as i32 - 1) as usize;
        if next == index {
            return false;
        }
        self.bar_focus = Some(next);
        true
    }

    fn row_len(model: &TorBoxModel, row: usize) -> usize {
        row_items(model, row).len()
    }

    fn ensure_init(&mut self, model: &TorBoxModel) {
        if !self.initialized {
            self.initialized = true;
            self.row = 0;
            self.row_focus = [0; 6];
        }
        let rows = home_rows(model);
        if self.row >= rows {
            self.row = rows - 1;
        }
        for (row, focus) in self.row_focus.iter_mut().enumerate() {
            let len = Self::row_len(model, row);
            if len == 0 {
                *focus = 0;
            } else if *focus >= len {
                *focus = len - 1;
            }
        }
    }

    pub fn move_focus(&mut self, delta: i32, shared: &Shared, now: u32) -> bool {
        self.now_ms = now;
        {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.ensure_init(&model);
            let len = Self::row_len(&model, self.row);
            if len == 0 {
                return false;
            }
            let current = self.row_focus[self.row] as i32;
            let next = (current + delta).clamp(0, len as i32 - 1) as usize;
            if next == current as usize {
                return false;
            }
            self.row_focus[self.row] = next;
        }
        self.focus_changed_ms = now;
        self.kick_strip(delta, now);
        queue_home_window(shared, self.row, self.row_focus[self.row.min(5)]);
        self.recover_sky(now);
        true
    }

    pub fn move_row(&mut self, delta: i32, shared: &Shared, now: u32) -> bool {
        self.now_ms = now;
        let rows = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.ensure_init(&model);
            home_rows(&model)
        };
        let next = (self.row as i32 + delta).clamp(0, rows as i32 - 1) as usize;
        if next == self.row {
            return false;
        }
        self.row = next;
        self.focus_changed_ms = now;
        self.strip.jump(0.0);
        self.strip_last_ms = now;
        queue_home_window(shared, next, self.row_focus[next.min(5)]);
        self.recover_sky(now);
        true
    }

    /// Start (or retarget) the Home resting-poster slide: one poster width, clamped.
    fn kick_strip(&mut self, delta: i32, now: u32) {
        self.strip_last_ms = now;
        if crate::prefs::motion_mode().reduced() {
            self.strip.jump(0.0);
            return;
        }
        let step = 252.0 * f32::from(delta.signum() as i8);
        self.strip.pos = (self.strip.pos + step).clamp(-252.0, 252.0);
    }

    fn step_strip(&mut self, now: u32) {
        let dt_ms = now.wrapping_sub(self.strip_last_ms).min(50);
        self.strip_last_ms = now;
        if self.strip.pos == 0.0 && self.strip.vel == 0.0 {
            return;
        }
        if crate::prefs::motion_mode().reduced() {
            self.strip.jump(0.0);
            return;
        }
        if dt_ms == 0 {
            return;
        }
        let dt = dt_ms as f32 / 1000.0;
        let spec = crate::motion::STRIP;
        self.strip.step_zeta(0.0, spec.k, spec.zeta, dt);
        let _ = self.strip.land_if_still(0.0, dt);
    }

    fn sync_grid_scroll(&mut self, tag: u8, start_row: usize, pitch: f32, now: u32) {
        let reduced = crate::prefs::motion_mode().reduced();
        match self.grid_last {
            Some((last_tag, last_start)) if last_tag == tag => {
                if last_start != start_row {
                    if reduced {
                        self.grid_scroll.jump(0.0);
                    } else {
                        let delta = (start_row as f32 - last_start as f32) * pitch;
                        self.grid_scroll.pos = (self.grid_scroll.pos + delta).clamp(-pitch, pitch);
                    }
                }
            }
            _ => self.grid_scroll.jump(0.0),
        }
        self.grid_last = Some((tag, start_row));
        self.step_grid_scroll(now);
    }

    fn step_grid_scroll(&mut self, now: u32) {
        let dt_ms = now.wrapping_sub(self.grid_last_ms).min(50);
        self.grid_last_ms = now;
        if self.grid_scroll.pos == 0.0 && self.grid_scroll.vel == 0.0 {
            return;
        }
        if crate::prefs::motion_mode().reduced() {
            self.grid_scroll.jump(0.0);
            return;
        }
        if dt_ms == 0 {
            return;
        }
        let dt = dt_ms as f32 / 1000.0;
        let spec = crate::motion::GRID;
        self.grid_scroll.step_zeta(0.0, spec.k, spec.zeta, dt);
        let _ = self.grid_scroll.land_if_still(0.0, dt);
    }

    /// Draw the navigation line and the clock. `home` is the Home page, where the line never folds.
    pub fn draw_top_bar(
        &mut self,
        p: Painter,
        active: usize,
        focused: Option<usize>,
        home: bool,
        now: u32,
    ) {
        let layout = nav_pill_layout();
        self.line.step(&layout, active, focused, home, now);
        draw_nav_line(p, &layout, &self.line, home);
        draw_clock(p);
    }

    fn step_season_pill(&mut self, target: Rect, now: u32) -> (f32, f32) {
        let cx = target.x + target.w * 0.5;
        let w = target.w;
        let dt_ms = now.wrapping_sub(self.season_pill_ms).min(50);
        if self.season_pill_target.is_none() || crate::prefs::motion_mode().reduced() {
            self.season_pill.jump(cx);
            self.season_pill_w.jump(w);
        } else if dt_ms > 0 {
            let dt = dt_ms as f32 / 1000.0;
            let spec = crate::motion::PILL;
            self.season_pill.step_zeta(cx, spec.k, spec.zeta, dt);
            self.season_pill_w.step_zeta(w, spec.k, spec.zeta, dt);
            let _ = self.season_pill.land_if_still(cx, dt);
            let _ = self.season_pill_w.land_if_still(w, dt);
        }
        self.season_pill_target = Some((cx, w));
        self.season_pill_ms = now;
        (self.season_pill.pos, self.season_pill_w.pos)
    }

    fn grid_moving(&self) -> bool {
        self.grid_scroll.pos != 0.0 || self.grid_scroll.vel != 0.0
    }

    /// True while any Detail/grid/top-bar motion still needs redraw ticks.
    pub fn page_animating(&self, now: u32) -> bool {
        if self.detail_animating(now) {
            return true;
        }
        if self.grid_moving() {
            return true;
        }
        // Keep drawing until the delayed "Loading" line has appeared.
        if self
            .catalog_loading_since
            .is_some_and(|since| now.wrapping_sub(since) < LOADING_TEXT_MS + 50)
        {
            return true;
        }
        let pending =
            |spring: &nuvio_ui::Spring, width: &nuvio_ui::Spring, target: Option<(f32, f32)>| {
                target.is_some_and(|(cx, w)| {
                    (spring.pos - cx).abs() > 0.01
                        || spring.vel.abs() > 0.01
                        || (width.pos - w).abs() > 0.01
                        || width.vel.abs() > 0.01
                })
            };
        self.line.moving()
            || self.browse.moving(now)
            || pending(
                &self.season_pill,
                &self.season_pill_w,
                self.season_pill_target,
            )
    }

    fn animating(&self, now: u32) -> bool {
        now.wrapping_sub(self.focus_changed_ms) < 180
            || self.sky_phase != 0
            || self.strip.pos != 0.0
            || self.strip.vel != 0.0
    }

    /// The title whose picture a page shows: the focused one.
    fn picture_item(&self, shared: &Shared, page: torbox_ui::Page) -> Option<MetaPreview> {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match page {
            torbox_ui::Page::Home => row_items(&model, self.row)
                .get(self.row_focus[self.row.min(5)])
                .cloned(),
            torbox_ui::Page::Movies => model.catalog.items.get(self.catalog_focus[0]).cloned(),
            torbox_ui::Page::Series => model.catalog.items.get(self.catalog_focus[1]).cloned(),
            torbox_ui::Page::Library => torbox_ui::library_filtered_indices(&model)
                .get(self.library_focus)
                .and_then(|&i| model.saved.get(i))
                .map(|entry| entry.to_preview()),
            _ => None,
        }
    }

    /// Entering a page with a picture: drop the last page's unless it is the same title, so the
    /// right one fades in straight away.
    pub fn enter_picture(&mut self, shared: &Shared, page: torbox_ui::Page) {
        if !matches!(
            page,
            torbox_ui::Page::Home
                | torbox_ui::Page::Movies
                | torbox_ui::Page::Series
                | torbox_ui::Page::Library
        ) {
            return;
        }
        let wanted = self.picture_item(shared, page).map(|item| item.id);
        if self.sky_shown != wanted {
            self.sky_shown = None;
            self.sky_target = None;
            self.sky_phase = 0;
            self.sky_alpha = 0.0;
        }
    }

    /// The backdrop hides everything behind it, so the canvas under it need not be painted.
    pub fn picture_opaque(&self) -> bool {
        self.sky_alpha >= 1.0
            && self
                .sky_shown
                .as_deref()
                .is_some_and(|id| self.art.has_sky(id))
    }

    /// Movies, Series and Library: let the picture follow the focused poster. True to redraw.
    pub fn tick_browse(&mut self, now: u32, shared: &Shared, page: torbox_ui::Page) -> bool {
        self.now_ms = now;
        self.retry_failed_art(now);
        let item = self.picture_item(shared, page);
        self.step_sky(now, shared, item);
        let active = self.sky_phase != 0;
        let final_frame = self.was_animating && !active;
        self.was_animating = active;
        active || final_frame
    }

    fn retry_failed_art(&mut self, now: u32) {
        if self.failed_clear_ms == 0 || now.wrapping_sub(self.failed_clear_ms) >= 60_000 {
            self.failed_clear_ms = now.max(1);
            let mut store = lock_art();
            store.failed_plates.clear();
            store.failed_stills.clear();
            store.failed_skies.clear();
            store.failed_logos.clear();
        }
    }

    /// Focus left a title while its picture was still changing: settle on what is shown.
    fn recover_sky(&mut self, now: u32) {
        if self.sky_phase != 0 {
            self.sky_recover_from = self.sky_alpha;
            self.sky_phase = 3;
            self.sky_phase_start_ms = now;
        }
    }

    fn step_sky(&mut self, now: u32, shared: &Shared, item: Option<MetaPreview>) {
        if let Some(item) = item {
            if self.sky_phase == 0 && self.sky_shown.as_deref() != Some(item.id.as_str()) {
                let rest =
                    self.sky_shown.is_none() || now.wrapping_sub(self.focus_changed_ms) >= 650;
                if rest {
                    if sky_settled(&item.id) {
                        self.sky_target = Some(item.id.clone());
                        if self.sky_shown.is_none() {
                            self.sky_shown = Some(item.id.clone());
                            self.sky_phase = 2;
                            self.sky_phase_start_ms = now;
                            self.sky_alpha = 0.0;
                        } else {
                            self.sky_phase = 1;
                            self.sky_phase_start_ms = now;
                            self.sky_alpha = 1.0;
                        }
                    } else {
                        // Only fetch the backdrop once focus has rested, so skimming a row does
                        // not start downloads for every title passed through.
                        queue_sky(shared, item.id.clone(), background_url(&item));
                    }
                }
            }
        }
        let (out_ms, in_ms) = if crate::prefs::motion_mode().reduced() {
            (40.0, 40.0)
        } else {
            (200.0, 300.0)
        };
        if self.sky_phase == 1 {
            let t = (now.wrapping_sub(self.sky_phase_start_ms) as f32 / out_ms).clamp(0.0, 1.0);
            self.sky_alpha = 1.0 - ease(t);
            if t >= 1.0 {
                if let Some(target) = self.sky_target.clone() {
                    self.sky_shown = Some(target);
                }
                self.sky_phase = 2;
                self.sky_phase_start_ms = now;
                self.sky_alpha = 0.0;
            }
        } else if self.sky_phase == 2 {
            let t = (now.wrapping_sub(self.sky_phase_start_ms) as f32 / in_ms).clamp(0.0, 1.0);
            self.sky_alpha = ease(t);
            if t >= 1.0 {
                self.sky_alpha = 1.0;
                self.sky_phase = 0;
            }
        } else if self.sky_phase == 3 {
            let t = (now.wrapping_sub(self.sky_phase_start_ms) as f32 / 150.0).clamp(0.0, 1.0);
            self.sky_alpha = self.sky_recover_from + (1.0 - self.sky_recover_from) * ease(t);
            if t >= 1.0 {
                self.sky_alpha = 1.0;
                self.sky_phase = 0;
            }
        }
    }

    pub fn tick(&mut self, now: u32, shared: &Shared) -> bool {
        self.now_ms = now;
        self.retry_failed_art(now);
        self.step_strip(now);
        {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.ensure_init(&model);
        }
        let item = self.picture_item(shared, torbox_ui::Page::Home);
        self.step_sky(now, shared, item);
        let active = self.animating(now);
        let final_frame = self.was_animating && !active;
        self.was_animating = active;
        // The launch splash needs its own ticks: the animation/exit frames and the hold timeout.
        let splash_wait = if !self.splash_done && self.splash_start.is_some() {
            let start = self.splash_start.unwrap_or(now);
            if self.splash_release.is_some() {
                true
            } else if crate::prefs::motion_mode().reduced() {
                now.wrapping_sub(start) >= crate::motion::SPLASH_HOLD_LIMIT_MS
            } else {
                self.splash_t < crate::motion::SPLASH_END_MS
                    || now.wrapping_sub(start) >= crate::motion::SPLASH_HOLD_LIMIT_MS
            }
        } else {
            false
        };
        active || final_frame || splash_wait
    }

    fn upload_pending(&mut self) {
        // While moving, spread texture uploads across frames instead of stalling one frame.
        let animating = self.animating(self.now_ms) || self.grid_moving() || !self.splash_done;
        let mut budget = if animating { 2usize } else { usize::MAX };
        let (plates, skies, stills, logos) = {
            let mut store = lock_art();
            let plates = drain_bounded(&mut store.plates, &mut budget);
            for (id, _) in &plates {
                store.uploaded_plates.insert(id.clone());
            }
            // A 2 MB backdrop upload during the leap can hitch a frame; hold skies back until
            // the lamp has landed.
            let splash_busy = !self.splash_done
                && self.splash_release.is_none()
                && (crate::motion::SPLASH_LEAP_AT_MS..crate::motion::SPLASH_LAND_MS)
                    .contains(&self.splash_t);
            let skies = if splash_busy {
                Vec::new()
            } else {
                let skies = drain_bounded(&mut store.skies, &mut budget);
                for (id, _) in &skies {
                    store.uploaded_skies.insert(id.clone());
                }
                skies
            };
            let stills = drain_bounded(&mut store.stills, &mut budget);
            for (id, _) in &stills {
                store.uploaded_stills.insert(id.clone());
            }
            let logos = drain_bounded(&mut store.logos, &mut budget);
            for (id, _) in &logos {
                store.uploaded_logos.insert(id.clone());
            }
            let waiting = !(store.plates.is_empty()
                && store.skies.is_empty()
                && store.stills.is_empty()
                && store.logos.is_empty());
            if waiting {
                // Over this frame's budget: ask for another frame, or the rest would sit unseen.
                nuvio_machine::motion::report::note_motion();
            }
            (plates, skies, stills, logos)
        };
        let mut uploaded = false;
        for (id, art) in plates {
            uploaded |= self.art.upload_plate(&id, &art.full);
        }
        for (id, sky) in skies {
            uploaded |= self.art.upload_sky(&id, &sky);
        }
        for (id, rgba) in stills {
            uploaded |= self.art.upload_still(&id, &rgba);
        }
        for (id, art) in logos {
            uploaded |= self.art.upload_logo(&id, &art.rgba, art.w, art.h);
        }
        if uploaded {
            let (plates, skies, stills, logos) = self.art.counts();
            crate::profile::mark(&format!(
                "art: upload {plates} plates, {skies} skies, {stills} stills, {logos} logos"
            ));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Kit primitives: glass, top bar, clock
// ---------------------------------------------------------------------------------------------

/// A smoked-glass pane: soft vertical lift, a lit top rim and a dark contact shadow.
fn glass(p: Painter, r: Rect, radius: f32, lifted: bool, glow: Option<[f32; 4]>) {
    glass_impl(p, r, radius, lifted, glow, true);
}

fn glass_impl(
    p: Painter,
    r: Rect,
    radius: f32,
    lifted: bool,
    glow: Option<[f32; 4]>,
    tinted: bool,
) {
    // Contact shadow: one cheap translucent rounded quad under the pane (no blur pass).
    let shadow = Rect::new(r.x + 2.0, r.y + 10.0, r.w - 4.0, r.h);
    p.rect(
        shadow,
        radius,
        [0.01, 0.004, 0.012, 0.30],
        [0.01, 0.004, 0.012, 0.42],
        0.0,
    );
    if let Some(col) = glow {
        let expanded = Rect::new(r.x - 6.0, r.y - 4.0, r.w + 12.0, r.h + 10.0);
        p.rect(
            expanded,
            radius + 4.0,
            with_alpha(col, 0.16),
            with_alpha(col, 0.05),
            0.0,
        );
    }
    let (mut top, mut bot) = if lifted {
        ([0.22, 0.14, 0.19, 0.62], [0.11, 0.065, 0.12, 0.74])
    } else {
        ([0.20, 0.12, 0.18, 0.56], [0.10, 0.06, 0.11, 0.68])
    };
    // Dynamic element shading: every glass panel takes a light wash of the selected title's
    // colour (focus ink stays fixed Dusk Fire; the top bar is kept neutral).
    if tinted {
        let t = tint();
        top[0] = top[0] * 0.80 + t[0] * 0.20 * 0.62;
        top[1] = top[1] * 0.80 + t[1] * 0.20 * 0.62;
        top[2] = top[2] * 0.80 + t[2] * 0.20 * 0.62;
        bot[0] = bot[0] * 0.84 + t[0] * 0.16 * 0.5;
        bot[1] = bot[1] * 0.84 + t[1] * 0.16 * 0.5;
        bot[2] = bot[2] * 0.84 + t[2] * 0.16 * 0.5;
    }
    p.rect_rimmed_w(r, radius, top, bot, [1.0, 0.94, 0.86, 0.42], 1.4, 1.6);
    // Warm lift toward the top edge; subtle, never a gloss sweep.
    let lift = Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h * 0.55);
    p.rect(
        lift,
        (radius - 2.0).max(2.0),
        [1.0, 0.94, 0.86, 0.085],
        [1.0, 0.94, 0.86, 0.0],
        0.0,
    );
}

fn local_time_text() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::localtime_r(&now, &mut tm) };
    if ok.is_null() {
        return String::new();
    }
    let h24 = tm.tm_hour;
    let h12 = if h24 % 12 == 0 { 12 } else { h24 % 12 };
    format!("{h12}:{:02}", tm.tm_min)
}

fn ends_text(minutes: u32) -> Option<String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::localtime_r(&now, &mut tm) };
    if ok.is_null() {
        return None;
    }
    let start = tm.tm_hour * 60 + tm.tm_min + minutes as i32;
    let end = start.rem_euclid(24 * 60);
    let h24 = end / 60;
    let mm = end % 60;
    let h12 = (h24 + 11) % 12 + 1;
    Some(format!("Ends {h12}:{mm:02}"))
}

/// Navigation line: one row of words drawn straight on the picture, starting on the margin.
const LINE_Y: f32 = 72.0;
const LINE_X: f32 = MARGIN;
const LINE_SIZE: c_int = 28;
const LINE_PAD: f32 = 22.0;
const LINE_PILL_H: f32 = 52.0;
const LINE_CHEVRON: f32 = 22.0;
const LINE_CHEVRON_GAP: f32 = 10.0;

/// Left edge and width of each word's pill.
fn nav_pill_layout() -> Vec<(f32, f32)> {
    let mut x = LINE_X - LINE_PAD;
    NAV_LABELS
        .iter()
        .map(|label| {
            let w = text_width(label, LINE_SIZE, FACE_BOLD) + LINE_PAD * 2.0;
            let item = (x, w);
            x += w + 4.0;
            item
        })
        .collect()
}

fn nav_pill_geometry(index: usize) -> (f32, f32) {
    nav_pill_layout()
        .get(index)
        .map(|&(x, w)| (x + w * 0.5, w))
        .unwrap_or((960.0, 80.0))
}

/// The line at rest on Home, for the launch hand-over.
fn top_bar(p: Painter, focused: Option<usize>) {
    let layout = nav_pill_layout();
    let mut line = NavLine::default();
    line.step(&layout, 0, focused, true, 0);
    draw_nav_line(p, &layout, &line, true);
    draw_clock(p);
}

fn line_pill(p: Painter, x: f32, w: f32, color: [f32; 4]) {
    let r = Rect::new(x, LINE_Y - LINE_PILL_H * 0.5, w, LINE_PILL_H);
    p.rect(r, LINE_PILL_H * 0.5, color, color, 0.0);
}

fn draw_nav_line(p: Painter, layout: &[(f32, f32)], line: &NavLine, home: bool) {
    let active = line.active;
    let name_x = line.name.pos.round();
    // The pill stays with the chosen word while that word slides to the margin.
    let (pill_x, pill_w) = if line.goal[1] == 0.0 && line.word == active {
        (name_x - LINE_PAD, layout[active].1)
    } else {
        (line.pill.pos - line.pill_w.pos * 0.5, line.pill_w.pos)
    };
    let pale = line.open
        * if line.word == active {
            1.0 - line.warm
        } else {
            1.0
        };
    let pale = if home || line.goal[1] > 0.0 {
        pale
    } else {
        0.0
    };
    if pale > 0.004 {
        line_pill(
            p,
            name_x - LINE_PAD,
            layout[active].1,
            [1.0, 0.94, 0.86, 0.16 * pale],
        );
    }
    if line.warm > 0.004 {
        line_pill(p, pill_x, pill_w, with_alpha(fire(), line.warm));
    }
    for (i, label) in NAV_LABELS.iter().enumerate() {
        let (x, color) = if i == active {
            (name_x, CREAM)
        } else {
            (layout[i].0 + LINE_PAD, with_alpha(SAND, line.open))
        };
        if color[3] > 0.004 {
            let word = (x, layout[i].1 - LINE_PAD * 2.0);
            line_word(p, label, word, color, (pill_x, pill_w, line.warm));
        }
    }
    let folded = 1.0 - line.open;
    if folded > 0.004 {
        let x = name_x + layout[active].1 - LINE_PAD * 2.0 + LINE_CHEVRON_GAP;
        nuvio_ui::icons::draw(
            p,
            nuvio_ui::icons::Icon::Chevron,
            Rect::new(x, LINE_Y - LINE_CHEVRON * 0.5, LINE_CHEVRON, LINE_CHEVRON),
            with_alpha(SAND, 0.8 * folded),
        );
    }
}

/// One word, its letters dark only where the orange pill covers them.
fn line_word(
    p: Painter,
    label: &str,
    (x, w): (f32, f32),
    color: [f32; 4],
    (pill_x, pill_w, warm): (f32, f32, f32),
) {
    let draw = |color| text_vcenter(p, label, x, LINE_Y, LINE_SIZE, color, 0, FACE_BOLD);
    let (left, right) = (x - 4.0, x + w + 4.0);
    let pill_right = pill_x + pill_w;
    if warm <= 0.004 || pill_right <= left || pill_x >= right {
        return draw(color);
    }
    let dark: [f32; 4] = std::array::from_fn(|i| crate::motion::lerp(color[i], INK[i], warm));
    if pill_x <= left && pill_right >= right {
        return draw(dark);
    }
    let parts = [
        (left, pill_x.min(right), color),
        (pill_x.max(left), pill_right.min(right), dark),
        (pill_right.max(left), right, color),
    ];
    for (from, to, color) in parts {
        if to > from {
            p.clip(Rect::new(from, LINE_Y - 30.0, to - from, 60.0));
            draw(color);
        }
    }
    p.clip_clear();
}

/// Cell centres of a clock text ending on `right`: digits 18 wide, colon 10, so it never shifts.
fn clock_cells(text: &str, right: f32) -> Vec<(char, f32)> {
    let cell = |c: char| if c == ':' { 10.0 } else { 18.0 };
    let mut x = right - text.chars().map(cell).sum::<f32>();
    text.chars()
        .map(|c| {
            let centre = x + cell(c) * 0.5;
            x += cell(c);
            (c, centre)
        })
        .collect()
}

fn draw_clock(p: Painter) {
    for (c, x) in clock_cells(&local_time_text(), CONTENT_RIGHT) {
        let mut buf = [0u8; 4];
        text_vcenter(
            p,
            c.encode_utf8(&mut buf),
            x,
            LINE_Y,
            LINE_SIZE,
            SAND,
            1,
            FACE_BOLD,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Home screen
// ---------------------------------------------------------------------------------------------

struct FocusView {
    title: String,
    meta: String,
    synopsis: String,
    ends: String,
    row_label: String,
    hint: Option<String>,
}

fn focus_view(shared: &Shared, state: &State) -> Option<FocusView> {
    let model = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let items = row_items(&model, state.row);
    let item = items
        .get(state.row_focus[state.row.min(5)])
        .or_else(|| items.first())?;
    let year = item
        .release_info
        .as_deref()
        .or(item.released.as_deref())
        .filter(|v| !v.is_empty())
        .unwrap_or("");
    let genres = item
        .genres
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let mut parts = Vec::new();
    if !year.is_empty() {
        parts.push(year.to_string());
    }
    if let Some(mins) = item.runtime_minutes() {
        parts.push(if mins >= 60 {
            format!("{}h {:02}m", mins / 60, mins % 60)
        } else {
            format!("{mins}m")
        });
    }
    if !genres.is_empty() {
        parts.push(genres);
    }
    let ends = item
        .runtime_minutes()
        .and_then(ends_text)
        .unwrap_or_default();
    let shelf = model.home_shelves.get(state.row);
    let is_history = shelf.is_some_and(|s| s.kind == crate::shelves::ShelfKind::KeepWatching)
        || (shelf.is_none()
            && (state.row >= 2 || (state.row == 1 && model.home.series.is_empty())));
    if is_history {
        if let Some(label) =
            crate::history::progress_label(&crate::history::recent_entries(), &item.id)
        {
            parts.insert(0, label);
        }
    }
    let rows = home_rows(&model);
    let label_for = |row: usize| -> String {
        if let Some(shelf) = model.home_shelves.get(row) {
            return shelf.label.clone();
        }
        if row == 0 {
            "Popular movies".to_string()
        } else if row == 1 && !model.home.series.is_empty() {
            "Popular series".to_string()
        } else {
            "Recently played".to_string()
        }
    };
    let row_label = label_for(state.row);
    let hint = if state.row + 1 < rows {
        Some(format!("{}  ·  Down", label_for(state.row + 1)))
    } else if state.row > 0 {
        Some(format!("{}  ·  Up", label_for(state.row - 1)))
    } else {
        None
    };
    Some(FocusView {
        title: item.name.clone(),
        meta: parts.join("  ·  "),
        synopsis: item.description.clone().unwrap_or_default(),
        ends,
        row_label,
        hint,
    })
}

/// Flat OLED canvas: deep near-black with a faint top wash of the selected title's colour.
/// No landscape/pines/lookout background — content, glass and artwork carry the screen.
fn paint_canvas(p: Painter) {
    paint_canvas_from(p, 0.0);
}

/// The canvas colour at height `y`.
fn canvas_at(y: f32) -> [f32; 4] {
    let t = tint();
    let top = [
        0.050 + t[0] * 0.11,
        0.028 + t[1] * 0.11,
        0.052 + t[2] * 0.11,
    ];
    let bot = [0.020, 0.011, 0.024];
    let mix = |i: usize| crate::motion::lerp(top[i], bot[i], y / H);
    [mix(0), mix(1), mix(2), 1.0]
}

fn paint_canvas_from(p: Painter, y: f32) {
    let r = Rect::new(0.0, y, W, H - y);
    p.rect(r, 0.0, canvas_at(y), canvas_at(H), 0.0);
}

/// Page ground. `under_picture` leaves out the part an opaque browse picture will cover.
pub fn draw_shell(p: Painter, under_picture: bool) {
    paint_canvas_from(p, if under_picture { BROWSE_CLIP_Y } else { 0.0 });
}

// ---------------------------------------------------------------------------------------------
// Playback controls v4: minimal, content-first controls and compact stats.
// Design: docs/PLAYBACK-CONTROLS-V4.md. Drawn above the Starfish hardware video plane.
// ---------------------------------------------------------------------------------------------

#[cfg(feature = "wayland")]
fn fmt_clock(ms: i64) -> String {
    let total = (ms.max(0) / 1000) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(feature = "wayland")]
fn language_name(code: Option<&str>) -> String {
    let Some(code) = code else {
        return String::new();
    };
    let lower = code.trim().to_ascii_lowercase();
    let base = lower.split('-').next().unwrap_or(&lower);
    let name = match base {
        "eng" | "en" => "English",
        "spa" | "es" => "Spanish",
        "fre" | "fra" | "fr" => "French",
        "ger" | "deu" | "de" => "German",
        "ita" | "it" => "Italian",
        "por" | "pt" => "Portuguese",
        "rus" | "ru" => "Russian",
        "jpn" | "ja" => "Japanese",
        "kor" | "ko" => "Korean",
        "chi" | "zho" | "zh" => "Chinese",
        "ara" | "ar" => "Arabic",
        "hin" | "hi" => "Hindi",
        "tur" | "tr" => "Turkish",
        "dut" | "nld" | "nl" => "Dutch",
        "pol" | "pl" => "Polish",
        "swe" | "sv" => "Swedish",
        "nor" | "no" => "Norwegian",
        "dan" | "da" => "Danish",
        "fin" | "fi" => "Finnish",
        "gre" | "ell" | "el" => "Greek",
        "heb" | "he" => "Hebrew",
        "tha" | "th" => "Thai",
        "vie" | "vi" => "Vietnamese",
        "ind" | "id" => "Indonesian",
        "ces" | "cze" | "cs" => "Czech",
        "hun" | "hu" => "Hungarian",
        "ron" | "rum" | "ro" => "Romanian",
        "ukr" | "uk" => "Ukrainian",
        "fas" | "per" | "fa" => "Persian",
        "urd" | "ur" => "Urdu",
        "ben" | "bn" => "Bengali",
        "tam" | "ta" => "Tamil",
        "tel" | "te" => "Telugu",
        _ => "",
    };
    if !name.is_empty() {
        name.to_string()
    } else if lower.len() <= 3 {
        lower.to_ascii_uppercase()
    } else {
        lower
    }
}

#[cfg(feature = "wayland")]
fn channels_name(channels: Option<i64>) -> &'static str {
    match channels {
        Some(1) => "Mono",
        Some(2) => "Stereo",
        Some(6) => "5.1",
        Some(7) => "6.1",
        Some(8) => "7.1",
        _ => "",
    }
}

#[cfg(feature = "wayland")]
fn compact_audio_codec(codec: Option<&str>) -> &'static str {
    let lower = codec.unwrap_or("").to_ascii_lowercase();
    match lower.as_str() {
        "eac3" | "e-ac3" | "e-ac-3" | "ec-3" | "dd+" => "DD+",
        "ac3" | "ac-3" => "DD",
        "truehd" => "TrueHD",
        "dts-hd" | "dtshd" => "DTS-HD",
        "dts" => "DTS",
        "aac" => "AAC",
        "flac" => "FLAC",
        "opus" => "Opus",
        "mp3" => "MP3",
        "pcm" => "PCM",
        _ => "",
    }
}

#[cfg(feature = "wayland")]
fn sound_summary(codec: Option<&str>, channels: Option<i64>, atmos: bool) -> String {
    let mut parts = Vec::new();
    let codec = compact_audio_codec(codec);
    if !codec.is_empty() {
        parts.push(codec.to_string());
    }
    if !(atmos && channels == Some(1)) {
        let ch = channels_name(channels);
        if !ch.is_empty() {
            parts.push(ch.to_string());
        }
    }
    if atmos {
        parts.push("Atmos".to_string());
    }
    parts.join(" ")
}

#[cfg(feature = "wayland")]
fn audio_short_detail(track: &nuvio_play_uri::uriprobe_drive::AudioTrack) -> String {
    sound_summary(track.codec.as_deref(), track.channels, track.immersive)
}

#[cfg(feature = "wayland")]
fn audio_track_name(track: &nuvio_play_uri::uriprobe_drive::AudioTrack, index: usize) -> String {
    let lang = language_name(track.language.as_deref());
    if !lang.is_empty() {
        lang
    } else {
        format!("Track {}", index + 1)
    }
}

#[cfg(feature = "wayland")]
fn subtitle_track_name(track: &nuvio_play_uri::uriprobe_drive::SubtitleTrack) -> String {
    let lang = language_name(track.language.as_deref());
    if !lang.is_empty() {
        lang
    } else if let Some(title) = track.title.as_deref().filter(|t| !t.trim().is_empty()) {
        title.trim().to_string()
    } else {
        "Subtitles".to_string()
    }
}

#[cfg(feature = "wayland")]
fn audio_option_value(view: &crate::controls::ControlsView<'_>) -> String {
    if view.audio_tracks.is_empty() {
        return String::new();
    }
    let idx = view
        .selected_audio
        .unwrap_or(0)
        .min(view.audio_tracks.len() - 1);
    let track = &view.audio_tracks[idx];
    let mut parts = Vec::new();
    let lang = language_name(track.language.as_deref());
    if !lang.is_empty() {
        parts.push(lang);
    }
    let ch = channels_name(track.channels);
    if !ch.is_empty() {
        parts.push(ch.to_string());
    } else {
        let detail = audio_short_detail(track);
        if !detail.is_empty() {
            parts.push(detail);
        }
    }
    if parts.is_empty() {
        audio_track_name(track, idx)
    } else {
        parts.join(" ")
    }
}

#[cfg(feature = "wayland")]
fn subtitles_option_value(view: &crate::controls::ControlsView<'_>) -> String {
    if view.subtitles_enabled {
        if let Some(track) = view
            .selected_subtitle
            .and_then(|i| view.subtitle_tracks.get(i))
        {
            return ellipsis_to_fit(&subtitle_track_name(track), 26, FACE_MED, 130.0);
        }
    }
    "Off".to_string()
}

#[cfg(feature = "wayland")]
fn stats_option_value(view: &crate::controls::ControlsView<'_>) -> &'static str {
    match view.stats {
        crate::controls::StatsMode::Off => "Off",
        crate::controls::StatsMode::Short => "Short",
        crate::controls::StatsMode::Full => "Full",
    }
}

/// One surface: exact black smoke, no tint, rim, shadow or glow.
#[cfg(feature = "wayland")]
fn player_smoke(p: Painter, r: Rect, radius: f32, hdr: bool) {
    let alpha = if hdr { 0.78 } else { 0.66 };
    p.rect(
        r,
        radius,
        [0.0, 0.0, 0.0, alpha],
        [0.0, 0.0, 0.0, alpha],
        0.0,
    );
}

#[cfg(feature = "wayland")]
fn player_clock_width(text: &str, size: c_int) -> f32 {
    let cell = (size as f32 * 0.62).round();
    text.chars().count() as f32 * cell
}

#[cfg(feature = "wayland")]
fn player_clock(
    p: Painter,
    text: &str,
    x: f32,
    cy: f32,
    size: c_int,
    color: [f32; 4],
    bold: bool,
) -> f32 {
    let face = if bold { FACE_BOLD } else { FACE_MED };
    let cell = (size as f32 * 0.62).round();
    let mut cx = x;
    for ch in text.chars() {
        let s = ch.to_string();
        let w = text_width(&s, size, face);
        text_vcenter(p, &s, cx + (cell - w) * 0.5, cy, size, color, 0, face);
        cx += cell;
    }
    cx - x
}

#[cfg(feature = "wayland")]
fn player_dots(p: Painter, cx: f32, cy: f32, step: u8) {
    const ALPHA: [f32; 3] = [1.0, 0.55, 0.28];
    for i in 0..3 {
        let a = ALPHA[((step as usize + 3 - i) % 3).min(2)];
        p.rect(
            Rect::new(cx + (i as f32 - 1.0) * 11.0 - 7.0, cy - 7.0, 14.0, 14.0),
            7.0,
            with_alpha(CREAM, a),
            with_alpha(CREAM, a),
            0.0,
        );
    }
}

#[cfg(feature = "wayland")]
fn player_handle(p: Painter, x: f32, y: f32, focused: bool, going: i8) {
    if !focused {
        p.rect(
            Rect::new(x - 22.0, y - 22.0, 44.0, 44.0),
            22.0,
            [0.0, 0.0, 0.0, 0.72],
            [0.0, 0.0, 0.0, 0.72],
            0.0,
        );
        p.rect(
            Rect::new(x - 14.0, y - 14.0, 28.0, 28.0),
            14.0,
            CREAM,
            CREAM,
            0.0,
        );
        return;
    }
    p.rect(
        Rect::new(x - 52.0, y - 16.0, 104.0, 32.0),
        16.0,
        [0.0, 0.0, 0.0, 0.94],
        [0.0, 0.0, 0.0, 0.94],
        0.0,
    );
    p.rect(
        Rect::new(x - 20.0, y - 20.0, 40.0, 40.0),
        20.0,
        fire(),
        fire(),
        0.0,
    );
    for (side, icon) in [
        (-1i8, nuvio_ui::icons::Icon::ChevronLeft),
        (1i8, nuvio_ui::icons::Icon::Chevron),
    ] {
        let col = if going == side {
            fire()
        } else {
            with_alpha(CREAM, if going == 0 { 1.0 } else { 0.40 })
        };
        nuvio_ui::icons::draw(
            p,
            icon,
            Rect::new(x + side as f32 * 32.0 - 13.0, y - 13.0, 26.0, 26.0),
            col,
        );
    }
}

#[cfg(feature = "wayland")]
#[allow(clippy::too_many_arguments)]
fn player_line(
    p: Painter,
    x0: f32,
    x1: f32,
    y: f32,
    at: f32,
    buffered: Option<f32>,
    target: Option<f32>,
    focused: bool,
    hdr: bool,
) {
    let w = x1 - x0;
    let px = x0 + w * at.clamp(0.0, 1.0);
    player_smoke(p, Rect::new(x0 - 4.0, y - 7.0, w + 8.0, 14.0), 7.0, hdr);
    p.rect(
        Rect::new(x0, y - 3.0, w, 6.0),
        3.0,
        with_alpha(CREAM, 0.26),
        with_alpha(CREAM, 0.26),
        0.0,
    );
    if let Some(frac) = buffered {
        let bw = w * frac.clamp(0.0, 1.0);
        if bw > 1.0 {
            p.rect(
                Rect::new(x0, y - 3.0, bw, 6.0),
                3.0,
                with_alpha(CREAM, 0.26),
                with_alpha(CREAM, 0.26),
                0.0,
            );
        }
    }
    if let Some(tf) = target {
        let tx = x0 + w * tf.clamp(0.0, 1.0);
        let (lo, hi) = if px <= tx { (px, tx) } else { (tx, px) };
        let played_w = (lo - x0).max(0.0);
        if played_w > 1.0 {
            p.rect(
                Rect::new(x0, y - 3.0, played_w, 6.0),
                3.0,
                CREAM,
                CREAM,
                0.0,
            );
        }
        if hi - lo > 0.5 {
            p.rect(
                Rect::new(lo, y - 3.0, hi - lo, 6.0),
                0.0,
                with_alpha(CREAM, 0.62),
                with_alpha(CREAM, 0.62),
                0.0,
            );
        }
        p.rect(
            Rect::new(px - 2.0, y - 7.0, 4.0, 14.0),
            2.0,
            CREAM,
            CREAM,
            0.0,
        );
        let going = if tx > px {
            1
        } else if tx < px {
            -1
        } else {
            0
        };
        player_handle(p, tx, y, true, going);
    } else {
        let played_w = (px - x0).max(0.0);
        if played_w > 1.0 {
            p.rect(
                Rect::new(x0, y - 3.0, played_w, 6.0),
                3.0,
                CREAM,
                CREAM,
                0.0,
            );
        }
        player_handle(p, px, y, focused, 0);
    }
}

#[cfg(feature = "wayland")]
fn player_endless(p: Painter, y: f32, hdr: bool) {
    player_smoke(p, Rect::new(716.0, y - 7.0, 488.0, 14.0), 7.0, hdr);
    p.rect(
        Rect::new(720.0, y - 3.0, 240.0, 6.0),
        3.0,
        with_alpha(CREAM, 0.0),
        with_alpha(CREAM, 0.0),
        0.0,
    );
    let _ = p;
    // Two short fading halves centred on 960, drawn as three bands each (no shader needed).
    for i in 0..6 {
        let t = i as f32 / 6.0;
        let a = t * 0.8;
        p.rect(
            Rect::new(720.0 + t * 240.0, y - 3.0, 40.0, 6.0),
            3.0,
            with_alpha(CREAM, a),
            with_alpha(CREAM, a),
            0.0,
        );
        p.rect(
            Rect::new(1200.0 - t * 240.0 - 40.0, y - 3.0, 40.0, 6.0),
            3.0,
            with_alpha(CREAM, a),
            with_alpha(CREAM, a),
            0.0,
        );
    }
    player_handle(p, 960.0, y, true, 0);
}

#[cfg(feature = "wayland")]
fn player_loading_dots(p: Painter, cx: f32, cy: f32, anim_ms: u32) {
    player_dots(p, cx, cy, ((anim_ms / 300) % 3) as u8);
}

/// While paused, a small label above the line says what this is: one line, low emphasis.
#[cfg(feature = "wayland")]
fn draw_paused_label(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    let line = ellipsis_to_fit(view.title, 26, FACE_MED, 1200.0);
    let w = text_width(&line, 26, FACE_MED);
    player_smoke(p, Rect::new(84.0, 878.0, w + 40.0, 52.0), 26.0, hdr);
    text_vcenter(
        p,
        &line,
        104.0,
        904.0,
        26,
        with_alpha(CREAM, 0.92),
        0,
        FACE_MED,
    );
}

/// Left: what is happening. One compact pill hugging its words.
#[cfg(feature = "wayland")]
fn draw_player_now(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    use crate::controls::Mode;
    const X: f32 = 96.0;
    const Y: f32 = 984.0;
    const H: f32 = 48.0;
    const CY: f32 = 1008.0;
    let real = view.reported_ms.or(view.elapsed_ms).unwrap_or(0).max(0);
    let rest = view.mode == Mode::Rest;
    let loading = view.loading;
    let duration = view.duration_ms.filter(|d| *d > 0);
    let clock = fmt_clock(real);
    let (one, two) = if loading {
        let pct = view
            .buffer_percent
            .map(|p| format!("Loading {p}%"))
            .unwrap_or_else(|| "Loading".to_string());
        (pct, String::new())
    } else if rest {
        (String::new(), String::new())
    } else if let Some(dur) = duration {
        (
            String::new(),
            format!("{} left", fmt_clock((dur - real).max(0))),
        )
    } else {
        (String::new(), "Length not known".to_string())
    };
    let words_w = if loading {
        text_width(&one, 28, FACE_BOLD)
    } else {
        player_clock_width(&clock, 28)
    };
    let second_w = if two.is_empty() {
        0.0
    } else {
        14.0 + text_width(&two, 24, FACE_MED)
    };
    let w = 52.0 + words_w + second_w + 22.0;
    player_smoke(p, Rect::new(X, Y, w, H), 24.0, hdr);
    if loading {
        player_loading_dots(p, X + 28.0, CY, view.anim_ms);
        text_vcenter(p, &one, X + 52.0, CY, 28, CREAM, 0, FACE_BOLD);
        return;
    }
    let icon = if view.paused {
        nuvio_ui::icons::Icon::Play
    } else {
        nuvio_ui::icons::Icon::Pause
    };
    nuvio_ui::icons::draw(
        p,
        icon,
        Rect::new(X + 28.0 - 14.0, CY - 14.0, 28.0, 28.0),
        CREAM,
    );
    let cw = player_clock(p, &clock, X + 52.0, CY, 28, CREAM, true);
    if !two.is_empty() {
        text_vcenter(p, &two, X + 52.0 + cw + 14.0, CY, 24, SAND, 0, FACE_MED);
    }
}

/// Right: Audio, Subtitles, Stats. Only the focused option opens into words.
#[cfg(feature = "wayland")]
fn draw_player_options(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    use crate::controls::{FOCUS_AUDIO, FOCUS_STATS, FOCUS_SUBTITLES};
    const R: f32 = 1824.0;
    const Y: f32 = 984.0;
    const H: f32 = 48.0;
    const CY: f32 = 1008.0;
    const CELL: f32 = 56.0;
    let audio = audio_option_value(view);
    let subs = subtitles_option_value(view);
    let stats = stats_option_value(view).to_string();
    let unavailable_audio = view.audio_tracks.is_empty();
    let unavailable_subs = view.subtitle_tracks.is_empty();
    let items = [
        (
            FOCUS_AUDIO,
            "Audio",
            audio.as_str(),
            nuvio_ui::icons::Icon::Audio,
            unavailable_audio,
        ),
        (
            FOCUS_SUBTITLES,
            "Subtitles",
            subs.as_str(),
            nuvio_ui::icons::Icon::Cc,
            unavailable_subs,
        ),
        (
            FOCUS_STATS,
            "Stats",
            stats.as_str(),
            nuvio_ui::icons::Icon::Info,
            false,
        ),
    ];
    let widths: Vec<f32> = items
        .iter()
        .map(|(focus, name, value, _, _)| {
            if view.focus == *focus {
                54.0 + text_width(name, 26, FACE_BOLD)
                    + 10.0
                    + text_width(value, 26, FACE_MED)
                    + 24.0
            } else {
                CELL
            }
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let x0 = R - total;
    player_smoke(p, Rect::new(x0, Y, total, H), 24.0, hdr);
    let mut x = x0;
    for ((focus, name, value, icon, unavailable), w) in items.into_iter().zip(widths) {
        let lit = view.focus == focus;
        if lit {
            p.rect(Rect::new(x, Y, w, H), 24.0, fire(), fire(), 0.0);
            nuvio_ui::icons::draw(
                p,
                icon,
                Rect::new(x + 30.0 - 14.0, CY - 14.0, 28.0, 28.0),
                INK,
            );
            let nw = text_width(name, 26, FACE_BOLD);
            text_vcenter(p, name, x + 54.0, CY, 26, INK, 0, FACE_BOLD);
            if !value.is_empty() {
                text_vcenter(p, value, x + 54.0 + nw + 10.0, CY, 26, INK, 0, FACE_MED);
            }
        } else {
            let ink = if unavailable {
                with_alpha(CREAM, 0.36)
            } else {
                CREAM
            };
            nuvio_ui::icons::draw(
                p,
                icon,
                Rect::new(x + w * 0.5 - 14.0, CY - 14.0, 28.0, 28.0),
                ink,
            );
        }
        x += w;
    }
}

#[cfg(feature = "wayland")]
fn player_amount(delta_ms: i64) -> String {
    let secs = delta_ms.abs() / 1000;
    if secs < 60 {
        format!("{secs} s")
    } else {
        format!(
            "{}{}",
            if delta_ms < 0 { "-" } else { "+" },
            fmt_clock(delta_ms.abs())
        )
    }
}

#[cfg(feature = "wayland")]
fn draw_player_chip(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    let Some(seek) = view.seek else {
        return;
    };
    const CY: f32 = 1008.0;
    const H: f32 = 56.0;
    let delta = seek.delta_ms;
    let big = player_amount(delta);
    let small = fmt_clock(seek.target_ms);
    let big_w = text_width(&big, 34, FACE_BOLD);
    let small_w = text_width(&small, 28, FACE_MED);
    let w = 26.0 + 34.0 + 16.0 + big_w + 20.0 + small_w + 28.0;
    let x = 960.0 - w * 0.5;
    player_smoke(p, Rect::new(x, CY - H * 0.5, w, H), H * 0.5, hdr);
    let glyph = |p: Painter, gx: f32| {
        if seek.waiting {
            player_dots(p, gx + 17.0, CY, ((view.anim_ms / 300) % 3) as u8);
        } else {
            let icon = if delta < 0 {
                nuvio_ui::icons::Icon::Rewind
            } else {
                nuvio_ui::icons::Icon::FastForward
            };
            nuvio_ui::icons::draw(p, icon, Rect::new(gx, CY - 17.0, 34.0, 34.0), CREAM);
        }
    };
    if delta < 0 {
        glyph(p, x + 26.0);
        text_vcenter(p, &big, x + 76.0, CY, 34, CREAM, 0, FACE_BOLD);
        text_vcenter(
            p,
            &small,
            x + 76.0 + big_w + 20.0,
            CY,
            28,
            SAND,
            0,
            FACE_MED,
        );
    } else {
        text_vcenter(p, &small, x + 28.0, CY, 28, SAND, 0, FACE_MED);
        let tx = x + 28.0 + small_w + 20.0;
        text_vcenter(p, &big, tx, CY, 34, CREAM, 0, FACE_BOLD);
        glyph(p, tx + big_w + 16.0);
    }
}

#[cfg(feature = "wayland")]
fn draw_player_note(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    let Some(text) = view.notice else {
        return;
    };
    const CY: f32 = 1008.0;
    const H: f32 = 56.0;
    let lead = if view.notice_alert { 42.0 } else { 0.0 };
    let tw = text_width(text, 28, FACE_BOLD);
    let w = 26.0 + lead + tw + 28.0;
    let x = 960.0 - w * 0.5;
    player_smoke(p, Rect::new(x, CY - H * 0.5, w, H), H * 0.5, hdr);
    if view.notice_alert {
        nuvio_ui::icons::draw(
            p,
            nuvio_ui::icons::Icon::Alert,
            Rect::new(x + 26.0, CY - 16.0, 30.0, 30.0),
            CREAM,
        );
    }
    text_vcenter(p, text, x + 26.0 + lead, CY, 28, CREAM, 0, FACE_BOLD);
}

#[cfg(feature = "wayland")]
#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
fn draw_player_picker(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    use crate::controls::TrackKind;
    let Some((kind, focus, top)) = view.picker else {
        return;
    };
    let mut rows: Vec<(String, String, bool)> = Vec::new();
    match kind {
        TrackKind::Audio => {
            for (i, track) in view.audio_tracks.iter().enumerate() {
                rows.push((
                    audio_track_name(track, i),
                    audio_short_detail(track),
                    view.selected_audio == Some(i),
                ));
            }
        }
        TrackKind::Subtitles => {
            rows.push(("Off".to_string(), String::new(), !view.subtitles_enabled));
            for (i, track) in view.subtitle_tracks.iter().enumerate() {
                let detail = track
                    .codec
                    .as_deref()
                    .map(|c| c.to_ascii_uppercase())
                    .unwrap_or_default();
                rows.push((
                    subtitle_track_name(track),
                    detail,
                    view.subtitles_enabled && view.selected_subtitle == Some(i),
                ));
            }
        }
    }
    if rows.is_empty() {
        return;
    }
    const W: f32 = 460.0;
    const ROW: f32 = 56.0;
    const END: f32 = 972.0;
    let visible = rows.len().min(5);
    let h = 16.0 + visible as f32 * ROW;
    let x = 1824.0 - W;
    let y = END - h;
    player_smoke(p, Rect::new(x, y, W, h), 28.0, hdr);
    let top = top.min(rows.len().saturating_sub(visible));
    for i in 0..visible {
        let idx = top + i;
        let Some((name, detail, chosen)) = rows.get(idx) else {
            break;
        };
        let ry = y + 8.0 + i as f32 * ROW;
        let cy = ry + ROW * 0.5;
        let lit = idx == focus;
        if lit {
            p.rect(
                Rect::new(x + 8.0, ry + 2.0, W - 16.0, ROW - 4.0),
                22.0,
                fire(),
                fire(),
                0.0,
            );
        }
        if *chosen {
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Check,
                Rect::new(x + 38.0 - 12.0, cy - 12.0, 24.0, 24.0),
                if lit { INK } else { CREAM },
            );
        }
        let name = ellipsis_to_fit(name, 26, FACE_BOLD, 190.0);
        let name_w = text_width(&name, 26, FACE_BOLD);
        text_vcenter(
            p,
            &name,
            x + 66.0,
            cy,
            26,
            if lit { INK } else { CREAM },
            0,
            FACE_BOLD,
        );
        let _ = name_w;
        if !detail.is_empty() {
            let detail = ellipsis_to_fit(detail, 24, FACE_MED, 150.0);
            text_vcenter(
                p,
                &detail,
                x + W - 32.0,
                cy,
                24,
                if lit { INK } else { SAND },
                2,
                FACE_MED,
            );
        }
    }
    if rows.len() > 5 {
        p.rect(
            Rect::new(x + W - 7.0, y + 30.0, 3.0, (h - 60.0) * 0.55),
            1.5,
            with_alpha(CREAM, 0.5),
            with_alpha(CREAM, 0.5),
            0.0,
        );
    }
}

#[cfg(feature = "wayland")]
fn draw_starting(p: Painter, view: &crate::controls::ControlsView<'_>) {
    const L: f32 = 96.0;
    const LINE_Y: f32 = 960.0;
    const ROW_Y: f32 = 1008.0;
    if !view.title.is_empty() {
        let title = ellipsis_to_fit(view.title, 34, FACE_BOLD, 1000.0);
        text_vcenter(p, &title, L, LINE_Y - 4.0, 34, CREAM, 0, FACE_BOLD);
    }
    player_loading_dots(p, L + 16.0, ROW_Y, view.anim_ms);
    text_vcenter(p, "Starting", L + 46.0, ROW_Y, 28, CREAM, 0, FACE_BOLD);
    if !view.facts.is_empty() {
        let x = L + 46.0 + text_width("Starting", 28, FACE_BOLD) + 20.0;
        let facts = ellipsis_to_fit(view.facts, 24, FACE_MED, 1824.0 - x);
        text_vcenter(p, &facts, x, ROW_Y, 24, SAND, 0, FACE_MED);
    }
}

// ---------------------------------------------------------------------------------------------
// Stats
// ---------------------------------------------------------------------------------------------

#[cfg(feature = "wayland")]
fn source_colour(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    match lower.as_str() {
        "" | "sdr" => "–".to_string(),
        "dolby vision" => "Dolby Vision".to_string(),
        "hdr10+" => "HDR10+".to_string(),
        "hdr10" => "HDR10".to_string(),
        "hlg" => "HLG".to_string(),
        _ => raw.to_string(),
    }
}

#[cfg(feature = "wayland")]
fn source_sound(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    match lower.as_str() {
        "" => "–".to_string(),
        "atmos" => "Atmos".to_string(),
        "truehd" => "TrueHD".to_string(),
        "dts-hd" => "DTS-HD".to_string(),
        "dts" => "DTS".to_string(),
        "dd+" => "Dolby Digital Plus".to_string(),
        "aac" => "AAC".to_string(),
        _ => raw.to_string(),
    }
}

#[cfg(feature = "wayland")]
fn parse_size_bytes(text: &str) -> Option<f64> {
    let mut parts = text.split_whitespace();
    let num: f64 = parts.next()?.parse().ok()?;
    let unit = parts.next().unwrap_or("MB").to_ascii_uppercase();
    let mult = match unit.as_str() {
        "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        "MB" => 1024.0 * 1024.0,
        "KB" => 1024.0,
        _ => 1.0,
    };
    Some(num * mult)
}

#[cfg(feature = "wayland")]
fn format_fps(rate: f64) -> String {
    let mut text = format!("{rate:.3}");
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    format!("{text} fps")
}

#[cfg(feature = "wayland")]
fn selected_audio_track<'a>(
    view: &'a crate::controls::ControlsView<'_>,
) -> Option<&'a nuvio_play_uri::uriprobe_drive::AudioTrack> {
    if view.audio_tracks.is_empty() {
        return None;
    }
    let idx = view
        .selected_audio
        .unwrap_or(0)
        .min(view.audio_tracks.len() - 1);
    view.audio_tracks.get(idx)
}

#[cfg(feature = "wayland")]
fn tv_audio_atmos(view: &crate::controls::ControlsView<'_>) -> bool {
    view.active_audio.is_some_and(|audio| audio.immersive)
        || selected_audio_track(view).is_some_and(|track| track.immersive)
}

#[cfg(feature = "wayland")]
fn tv_sound_short(view: &crate::controls::ControlsView<'_>) -> Option<String> {
    let track = selected_audio_track(view);
    let active = view.active_audio;
    if track.is_none() && active.is_none() {
        return None;
    }
    let codec = active
        .and_then(|audio| audio.codec.as_deref())
        .or_else(|| track.and_then(|track| track.codec.as_deref()));
    // Prefer the fuller channel count when the service's live event and track roster disagree;
    // webOS has been observed reporting 1 channel for a multichannel Atmos stream.
    let channels = active
        .and_then(|audio| audio.channels)
        .into_iter()
        .chain(track.and_then(|track| track.channels))
        .max();
    let detail = sound_summary(codec, channels, tv_audio_atmos(view));
    (!detail.is_empty()).then_some(detail)
}

#[cfg(feature = "wayland")]
fn tv_audio_codec<'a>(view: &'a crate::controls::ControlsView<'_>) -> Option<&'a str> {
    view.active_audio
        .and_then(|audio| audio.codec.as_deref())
        .or_else(|| selected_audio_track(view).and_then(|track| track.codec.as_deref()))
}

#[cfg(feature = "wayland")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AtmosClaim {
    None,
    Confirmed,
    Unconfirmed,
    Wrong,
}

#[cfg(feature = "wayland")]
fn atmos_claim(source: &str, codec: Option<&str>, tv_atmos: bool) -> AtmosClaim {
    if !source.trim().eq_ignore_ascii_case("atmos") {
        return AtmosClaim::None;
    }
    match compact_audio_codec(codec) {
        "" => AtmosClaim::None,
        "DD+" | "TrueHD" if tv_atmos => AtmosClaim::Confirmed,
        "DD+" | "TrueHD" => AtmosClaim::Unconfirmed,
        _ => AtmosClaim::Wrong,
    }
}

#[cfg(feature = "wayland")]
fn tv_picture(view: &crate::controls::ControlsView<'_>) -> Option<(String, Option<String>)> {
    let video = view.video?;
    let width = video.width?;
    let height = video.height?;
    let class = if width >= 3400 {
        "4K".to_string()
    } else if width >= 2400 {
        "1440p".to_string()
    } else if width >= 1600 {
        "1080p".to_string()
    } else if width >= 1100 {
        "720p".to_string()
    } else {
        format!("{height}p")
    };
    Some((format!("{width} × {height}"), Some(class)))
}

#[cfg(feature = "wayland")]
fn class_rank(class: &str) -> i32 {
    match class {
        "4K" => 4,
        "1440p" => 3,
        "1080p" => 2,
        "720p" => 1,
        _ => 0,
    }
}

#[cfg(feature = "wayland")]
fn picture_mismatch(source_res: &str, tv_class: Option<&str>) -> bool {
    let Some(tv_class) = tv_class else {
        return false;
    };
    let expected = match source_res.trim() {
        "4K" | "2160p" => 4,
        "1440p" => 3,
        "1080p" => 2,
        "720p" => 1,
        _ => return false,
    };
    class_rank(tv_class) < expected
}

#[cfg(feature = "wayland")]
fn colour_mismatch(source_hdr: &str, tv_hdr: Option<&str>) -> bool {
    let src = source_colour(source_hdr);
    let Some(tv) = tv_hdr else {
        return false;
    };
    matches!(src.as_str(), "Dolby Vision" | "HDR10" | "HLG") && tv != src && tv != "HDR10+"
}

#[cfg(feature = "wayland")]
fn ahead_secs(view: &crate::controls::ControlsView<'_>) -> Option<i64> {
    let end = view.buffered_end_ms?;
    let pos = view.reported_ms.or(view.elapsed_ms)?;
    Some(((end - pos).max(0) as f64 / 1000.0).round() as i64)
}

#[cfg(feature = "wayland")]
fn format_ahead(secs: i64) -> String {
    if secs >= 120 {
        format!("{} min ahead", ((secs as f64) / 60.0).round() as i64)
    } else {
        format!("{secs} s ahead")
    }
}

#[cfg(feature = "wayland")]
fn tv_bitrate_text(view: &crate::controls::ControlsView<'_>, unknown: &str) -> String {
    let bps = view
        .instant_bitrate_bps
        .or(view.total_bitrate_bps)
        .or_else(|| view.video.and_then(|v| v.current_bitrate))
        .or_else(|| view.video.and_then(|v| v.content_bitrate));
    match bps {
        Some(bps) => format!("{:.1} Mb/s", bps as f64 / 1_000_000.0),
        None => unknown.to_string(),
    }
}

#[cfg(feature = "wayland")]
fn source_average_bitrate(view: &crate::controls::ControlsView<'_>) -> String {
    let Some(source) = view.source else {
        return "–".to_string();
    };
    if source.size.is_empty() {
        return "–".to_string();
    }
    let Some(dur) = view.duration_ms.filter(|d| *d > 0) else {
        return "–".to_string();
    };
    let Some(bytes) = parse_size_bytes(&source.size) else {
        return "–".to_string();
    };
    let secs = dur as f64 / 1000.0;
    if secs <= 0.0 {
        "–".to_string()
    } else {
        format!("{:.0} Mb/s average", bytes * 8.0 / secs / 1_000_000.0)
    }
}

#[cfg(feature = "wayland")]
struct ShortVal {
    text: String,
    warn: bool,
    aside: String,
}

#[cfg(feature = "wayland")]
fn short_values(view: &crate::controls::ControlsView<'_>) -> Vec<ShortVal> {
    let mut out = Vec::new();
    let source = view.source;
    let source_res = source.map(|s| s.resolution.as_str()).unwrap_or("");
    let source_hdr = source.map(|s| s.hdr.as_str()).unwrap_or("");
    let source_audio = source.map(|s| s.audio.as_str()).unwrap_or("");

    if let Some((_, Some(class))) = tv_picture(view) {
        if picture_mismatch(source_res, Some(&class)) {
            out.push(ShortVal {
                text: format!("{class}, not {source_res}"),
                warn: true,
                aside: String::new(),
            });
        } else {
            out.push(ShortVal {
                text: class,
                warn: false,
                aside: String::new(),
            });
        }
    }
    if let Some(tv_hdr) = view.video.and_then(|v| v.hdr_type.as_deref()) {
        if colour_mismatch(source_hdr, Some(tv_hdr)) {
            let src = source_colour(source_hdr);
            out.push(ShortVal {
                text: format!("{tv_hdr}, not {src}"),
                warn: true,
                aside: String::new(),
            });
        } else {
            out.push(ShortVal {
                text: tv_hdr.to_string(),
                warn: false,
                aside: String::new(),
            });
        }
    }
    let sound = tv_sound_short(view);
    let claim = atmos_claim(source_audio, tv_audio_codec(view), tv_audio_atmos(view));
    match (sound, claim) {
        (Some(sound), AtmosClaim::Unconfirmed) => out.push(ShortVal {
            text: sound,
            warn: false,
            aside: "Atmos not confirmed".to_string(),
        }),
        (Some(sound), AtmosClaim::Wrong) => out.push(ShortVal {
            text: format!("{sound}, not Atmos"),
            warn: true,
            aside: String::new(),
        }),
        (Some(sound), _) => out.push(ShortVal {
            text: sound,
            warn: false,
            aside: String::new(),
        }),
        (None, _) => {}
    }
    if let Some(secs) = ahead_secs(view) {
        out.push(ShortVal {
            text: format_ahead(secs),
            warn: false,
            aside: String::new(),
        });
    }
    if out.is_empty() {
        out.push(ShortVal {
            text: "Waiting for the TV".to_string(),
            warn: false,
            aside: String::new(),
        });
    }
    out
}

#[cfg(feature = "wayland")]
fn draw_stats_short(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    const X: f32 = 96.0;
    const Y: f32 = 48.0;
    const H: f32 = 48.0;
    const CY: f32 = 72.0;
    const GAP: f32 = 40.0;
    let values = short_values(view);
    let mut w = 48.0;
    for (i, val) in values.iter().enumerate() {
        if i > 0 {
            w += GAP;
        }
        w += (if val.warn { 34.0 } else { 0.0 })
            + text_width(&val.text, 24, FACE_BOLD)
            + if val.aside.is_empty() {
                0.0
            } else {
                10.0 + text_width(&val.aside, 24, FACE_MED)
            };
    }
    player_smoke(p, Rect::new(X, Y, w, H), 24.0, hdr);
    let mut tx = X + 24.0;
    for (i, val) in values.iter().enumerate() {
        if i > 0 {
            p.rect(
                Rect::new(tx - GAP * 0.5 - 4.0, CY - 4.0, 8.0, 8.0),
                4.0,
                with_alpha(CREAM, 0.5),
                with_alpha(CREAM, 0.5),
                0.0,
            );
        }
        if val.warn {
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Alert,
                Rect::new(tx, CY - 14.0, 26.0, 26.0),
                CREAM,
            );
            tx += 34.0;
        }
        let tw = text_width(&val.text, 24, FACE_BOLD);
        text_vcenter(p, &val.text, tx, CY, 24, CREAM, 0, FACE_BOLD);
        tx += tw;
        if !val.aside.is_empty() {
            tx += 10.0;
            text_vcenter(p, &val.aside, tx, CY, 24, SAND, 0, FACE_MED);
            tx += text_width(&val.aside, 24, FACE_MED);
        }
        tx += GAP;
    }
}

#[cfg(feature = "wayland")]
struct StatRow {
    label: String,
    tv: String,
    source: String,
    warn: bool,
    quiet: bool,
}

#[cfg(feature = "wayland")]
#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
fn full_stat_rows(
    view: &crate::controls::ControlsView<'_>,
) -> (Vec<StatRow>, Vec<(String, String)>) {
    let unknown = if view.session_elapsed_ms >= 5000 {
        "Not reported"
    } else {
        "–"
    };
    let source = view.source;
    let source_res = source
        .map(|s| s.resolution.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "–".to_string());
    let source_hdr = source.map(|s| s.hdr.as_str()).unwrap_or("");
    let source_audio = source.map(|s| s.audio.as_str()).unwrap_or("");
    let tv_pic = tv_picture(view);
    let tv_class = tv_pic.as_ref().and_then(|(_, c)| c.as_deref());
    let tv_picture_text = tv_pic
        .as_ref()
        .map(|(dim, _)| dim.clone())
        .unwrap_or_else(|| unknown.to_string());
    let tv_hdr = view.video.and_then(|v| v.hdr_type.as_deref());
    let tv_fps = view
        .video
        .and_then(|v| v.frame_rate)
        .map(format_fps)
        .unwrap_or_else(|| unknown.to_string());
    let sound_short = tv_sound_short(view);
    let claim = atmos_claim(source_audio, tv_audio_codec(view), tv_audio_atmos(view));
    let tv_sound = sound_short.clone().unwrap_or_else(|| unknown.to_string());
    let sound_warn = claim == AtmosClaim::Wrong;
    let source_sound_text = if source_audio.trim().eq_ignore_ascii_case("atmos") {
        match claim {
            AtmosClaim::Unconfirmed => "Atmos, unconfirmed".to_string(),
            AtmosClaim::Confirmed | AtmosClaim::None | AtmosClaim::Wrong => "Atmos".to_string(),
        }
    } else {
        source_sound(source_audio)
    };
    let colour_warn = colour_mismatch(source_hdr, tv_hdr);
    let tv_colour = tv_hdr.unwrap_or(unknown).to_string();
    let source_colour_text = source_colour(source_hdr);
    let picture_warn = picture_mismatch(&source_res, tv_class);
    let tv_bitrate = tv_bitrate_text(view, unknown);
    let source_bitrate = source_average_bitrate(view);
    let rows = vec![
        StatRow {
            label: "Picture".into(),
            tv: tv_picture_text,
            source: source_res,
            warn: picture_warn,
            quiet: false,
        },
        StatRow {
            label: "Frame rate".into(),
            tv: tv_fps,
            source: "–".into(),
            warn: false,
            quiet: false,
        },
        StatRow {
            label: "Colour".into(),
            tv: tv_colour,
            source: source_colour_text,
            warn: colour_warn,
            quiet: false,
        },
        StatRow {
            label: "Sound".into(),
            tv: tv_sound,
            source: source_sound_text,
            warn: sound_warn,
            quiet: false,
        },
        StatRow {
            label: "Bitrate".into(),
            tv: tv_bitrate,
            source: source_bitrate,
            warn: false,
            quiet: false,
        },
    ]
    .into_iter()
    .map(|mut row| {
        let quiet = row.tv == "–" || row.tv == "Not reported";
        row.quiet = quiet;
        row
    })
    .collect();

    let ahead = ahead_secs(view).map(format_ahead);
    let waits = if view.buffering_count == 0 {
        "no waits".to_string()
    } else if view.buffering_ms > 0 {
        format!(
            "waited {} for {:.1} s",
            if view.buffering_count == 1 {
                "once".to_string()
            } else {
                format!("{} times", view.buffering_count)
            },
            view.buffering_ms as f64 / 1000.0
        )
    } else if view.buffering_count == 1 {
        "waited once".to_string()
    } else {
        format!("waited {} times", view.buffering_count)
    };
    let buffer = match ahead {
        Some(ahead) => format!("{ahead}, {waits}"),
        None => format!("–, {waits}"),
    };
    let link = match view.link_host.filter(|h| !h.is_empty()).unwrap_or("–") {
        "–" => "–".to_string(),
        host => match view.link_format.filter(|f| !f.is_empty()) {
            Some(format) => format!("{host}, {format}"),
            None => host.to_string(),
        },
    };
    let tail = vec![("Buffer".to_string(), buffer), ("Link".to_string(), link)];
    (rows, tail)
}

#[cfg(feature = "wayland")]
fn trim_left_to_fit(text: &str, size: c_int, face: c_int, max_width: f32) -> String {
    if text_width(text, size, face) <= max_width {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1
        && text_width(
            &format!("…{}", chars.iter().collect::<String>()),
            size,
            face,
        ) > max_width
    {
        chars.remove(0);
    }
    format!("…{}", chars.iter().collect::<String>())
}

#[cfg(feature = "wayland")]
fn draw_stats_card(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    const X: f32 = 96.0;
    const Y: f32 = 48.0;
    const W: f32 = 616.0;
    const STEP: f32 = 34.0;
    let (rows, tail) = full_stat_rows(view);
    let height = 32.0 + (rows.len() + tail.len()) as f32 * STEP + 10.0 + 32.0;
    player_smoke(p, Rect::new(X, Y, W, height), 28.0, hdr);
    let c1 = 120.0;
    let c2 = 258.0;
    let c3 = 456.0;
    let end = X + W - 24.0;
    let mut y = Y + 32.0;
    text_vcenter(p, "TV plays", c2, y, 24, SAND, 0, FACE_MED);
    text_vcenter(p, "Source says", c3, y, 24, SAND, 0, FACE_MED);
    for row in &rows {
        y += STEP;
        text_vcenter(p, &row.label, c1, y, 24, SAND, 0, FACE_MED);
        if row.warn {
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Alert,
                Rect::new(c2, y - 14.0, 26.0, 26.0),
                CREAM,
            );
        }
        let tx = c2 + if row.warn { 34.0 } else { 0.0 };
        let width = c3 - 12.0 - tx;
        let tv = ellipsis_to_fit(
            &row.tv,
            24,
            if row.quiet { FACE_MED } else { FACE_BOLD },
            width,
        );
        text_vcenter(
            p,
            &tv,
            tx,
            y,
            24,
            if row.quiet { SAND } else { CREAM },
            0,
            if row.quiet { FACE_MED } else { FACE_BOLD },
        );
        let src = ellipsis_to_fit(&row.source, 24, FACE_MED, end - c3);
        text_vcenter(p, &src, c3, y, 24, SAND, 0, FACE_MED);
    }
    y += 10.0;
    for (label, value) in &tail {
        y += STEP;
        text_vcenter(p, label, c1, y, 24, SAND, 0, FACE_MED);
        let fit_value = if label == "Link" {
            trim_left_to_fit(value, 24, FACE_BOLD, end - c2)
        } else {
            ellipsis_to_fit(value, 24, FACE_BOLD, end - c2)
        };
        text_vcenter(p, &fit_value, c2, y, 24, CREAM, 0, FACE_BOLD);
    }
}

#[cfg(feature = "wayland")]
fn draw_player_prompt(p: Painter, view: &crate::controls::ControlsView<'_>, hdr: bool) {
    use crate::skip::{Lookup, Offer, SegmentKind};
    let Some(prompt) = view.prompt else {
        return;
    };
    if prompt.alpha <= 0.004 || view.picker.is_some() || view.mode == crate::controls::Mode::Rest {
        return;
    }
    let pp = p.alpha(prompt.alpha);
    const RIGHT: f32 = 1824.0;
    const BOTTOM: f32 = 872.0;
    match prompt.offer {
        Offer::Skip { kind, .. } => {
            let label = match kind {
                SegmentKind::Intro => "Skip intro",
                SegmentKind::Recap => "Skip recap",
                SegmentKind::Credits => "Skip credits",
            };
            let tw = text_width(label, 28, FACE_BOLD);
            let w = 28.0 + tw + 14.0 + 28.0 + 24.0;
            let x = RIGHT - w;
            let y = BOTTOM - 56.0;
            let r = Rect::new(x, y, w, 56.0);
            if prompt.lit {
                pp.rect(r, 28.0, fire(), fire(), 0.0);
            } else {
                player_smoke(pp, r, 28.0, hdr);
            }
            let ink = if prompt.lit { INK } else { CREAM };
            text_vcenter(pp, label, x + 28.0, BOTTOM - 28.0, 28, ink, 0, FACE_BOLD);
            nuvio_ui::icons::draw(
                pp,
                nuvio_ui::icons::Icon::FastForward,
                Rect::new(RIGHT - 24.0 - 14.0, BOTTOM - 28.0 - 14.0, 28.0, 28.0),
                ink,
            );
        }
        Offer::Next => {
            let code = prompt.next.map(|n| n.label.as_str()).unwrap_or("");
            let title = prompt
                .next
                .map(|n| n.title.as_str())
                .filter(|t| !t.is_empty())
                .unwrap_or("Next episode");
            let head = match prompt.lookup {
                Lookup::Finding => "Finding a source".to_string(),
                Lookup::Missing => "No source found".to_string(),
                Lookup::Ready => match prompt.seconds_left {
                    Some(secs) => format!("Next in {secs} s"),
                    None => "Next episode".to_string(),
                },
            };
            draw_next_card_body(pp, view, prompt, title, code, &head, hdr);
        }
    }
}

#[cfg(feature = "wayland")]
fn draw_next_card_body(
    pp: Painter,
    view: &crate::controls::ControlsView<'_>,
    prompt: crate::controls::PromptView<'_>,
    title: &str,
    code: &str,
    head: &str,
    hdr: bool,
) {
    use crate::skip::Lookup;
    const RIGHT: f32 = 1824.0;
    const BOTTOM: f32 = 872.0;
    let first = if code.is_empty() {
        head.to_string()
    } else {
        format!("{head}  ·  {code}")
    };
    let lines = wrap_lines(title, 28, FACE_BOLD, 324.0, 2);
    let h = 104.0 + 34.0 * lines.len().saturating_sub(1) as f32;
    let x = RIGHT - 460.0;
    let y = BOTTOM - h;
    player_smoke(pp, Rect::new(x, y, 460.0, h), 28.0, hdr);
    let first_fit = ellipsis_to_fit(&first, 24, FACE_MED, 324.0);
    text_vcenter(pp, &first_fit, x + 28.0, y + 34.0, 24, SAND, 0, FACE_MED);
    for (i, line) in lines.iter().enumerate() {
        text_vcenter(
            pp,
            line,
            x + 28.0,
            y + 70.0 + i as f32 * 34.0,
            28,
            CREAM,
            0,
            FACE_BOLD,
        );
    }
    let cx = RIGHT - 20.0 - 32.0;
    let cy = y + h * 0.5;
    match prompt.lookup {
        Lookup::Finding => {
            let disc = Rect::new(cx - 32.0, cy - 32.0, 64.0, 64.0);
            let fill = [1.0, 1.0, 1.0, 0.14];
            pp.rect(disc, 32.0, fill, fill, 0.0);
            player_dots(pp, cx, cy, ((view.anim_ms / 300) % 3) as u8);
        }
        Lookup::Missing => {
            nuvio_ui::icons::draw(
                pp,
                nuvio_ui::icons::Icon::Alert,
                Rect::new(cx - 15.0, cy - 15.0, 30.0, 30.0),
                CREAM,
            );
        }
        Lookup::Ready => {
            let fill = if prompt.lit {
                fire()
            } else {
                [1.0, 0.953, 0.886, 0.14]
            };
            pp.rect(
                Rect::new(cx - 32.0, cy - 32.0, 64.0, 64.0),
                32.0,
                fill,
                fill,
                0.0,
            );
            let ink = if prompt.lit { INK } else { CREAM };
            nuvio_ui::icons::draw(
                pp,
                nuvio_ui::icons::Icon::Next,
                Rect::new(cx - 15.0, cy - 15.0, 30.0, 30.0),
                ink,
            );
        }
    }
}

/// Draw the v4 playback overlay and stats for one frame.
#[cfg(feature = "wayland")]
pub fn draw_controls(p: Painter, view: &crate::controls::ControlsView<'_>) {
    use crate::controls::{Mode, StatsMode};
    if view.starting {
        draw_starting(p, view);
    } else {
        let hdr = view.hdr;
        // Smoke controls (Controls/Rest) fade as a group; loading/seek/notes appear at once.
        let body = if view.mode == Mode::Hidden {
            p
        } else {
            p.alpha(view.alpha)
        };
        match view.mode {
            Mode::Hidden => {
                if view.loading && view.picker.is_none() {
                    draw_player_now(p, view, hdr);
                }
                if view.seek.is_some()
                    && view.picker.is_none()
                    && view.seek.is_some_and(|seek| seek.show_line)
                {
                    if let Some(dur) = view.duration_ms.filter(|d| *d > 0) {
                        let pos = view.reported_ms.or(view.elapsed_ms).unwrap_or(0).max(0) as f32
                            / dur as f32;
                        let buffered = view
                            .buffered_end_ms
                            .map(|end| (end as f32 / dur as f32).clamp(0.0, 1.0));
                        let target = view.seek.map(|seek| seek.target_ms as f32 / dur as f32);
                        player_line(p, 96.0, 1824.0, 960.0, pos, buffered, target, true, hdr);
                    } else {
                        player_endless(p, 960.0, hdr);
                    }
                }
            }
            Mode::Rest => draw_player_now(body, view, hdr),
            Mode::Controls => {
                if view.picker.is_some() {
                    // The line and left pill are hidden while a list is open.
                } else {
                    let dur = view.duration_ms.filter(|d| *d > 0);
                    let pos = view.reported_ms.or(view.elapsed_ms).unwrap_or(0).max(0);
                    if let Some(dur) = dur {
                        let at = pos as f32 / dur as f32;
                        let buffered = view
                            .buffered_end_ms
                            .map(|end| (end as f32 / dur as f32).clamp(0.0, 1.0));
                        let target = view.seek.map(|seek| seek.target_ms as f32 / dur as f32);
                        player_line(
                            body,
                            96.0,
                            1824.0,
                            960.0,
                            at,
                            buffered,
                            target,
                            view.focus == crate::controls::FOCUS_LINE,
                            hdr,
                        );
                    } else {
                        player_endless(body, 960.0, hdr);
                    }
                    draw_player_now(body, view, hdr);
                }
                draw_player_options(body, view, hdr);
            }
        }
        if view.mode == Mode::Controls && view.picker.is_some() {
            draw_player_picker(body, view, hdr);
        }

        if view.paused && !view.title.is_empty() {
            draw_paused_label(p, view, hdr);
        }
        draw_player_prompt(p, view, hdr);
        // Centre: one message or skip chip. The note replaces the chip.
        if view.notice.is_some() {
            draw_player_note(p, view, hdr);
        } else if view.seek.is_some() && view.mode != Mode::Rest {
            draw_player_chip(p, view, hdr);
        }
    }
    match view.stats {
        StatsMode::Off => {}
        StatsMode::Short => draw_stats_short(p, view, view.hdr),
        StatsMode::Full => draw_stats_card(p, view, view.hdr),
    }
}

/// Launch splash: the lamp climbs from the doorway of the n to the dot of the i and lights the
/// valley behind the word (docs/SPLASH-REDESIGN.md). The picture is a pure function of time `t`
/// from `splash-kit.png`; the exit freezes the picture and moves only the light and the lamp.
const SPLASH_KIT_W: f32 = 1920.0;
const SPLASH_KIT_H: f32 = 972.0;
const SPLASH_LAMP_R: f32 = 50.0;
const SPLASH_START: (f32, f32) = (563.0, 636.0);
const SPLASH_PERCH: (f32, f32) = (1202.0, 392.0);
const SPLASH_APEX: f32 = 236.0;
const SPLASH_POST_QUAD: f32 = 1173.0;
const SPLASH_REACH: [f32; 5] = [145.0, 220.0, 350.0, 510.0, 750.0];
const SPLASH_LIGHT: [[f32; 3]; 5] = [
    hex(0xFF, 0xF3, 0xE2),
    hex(0xEA, 0xD7, 0xC2),
    hex(0xC6, 0xB1, 0x9E),
    hex(0x96, 0x7F, 0x6E),
    hex(0x6A, 0x55, 0x4A),
];
const SPLASH_LIGHT_BASE: [f32; 3] = hex(0x43, 0x34, 0x2E);
const SPLASH_NIGHT_STRENGTH: f32 = 0.80;
const SPLASH_LIT_STRENGTH: f32 = 2.20;
const SPLASH_SKY: [(f32, [f32; 3]); 5] = [
    (150.0, hex(0x7A, 0x33, 0x40)),
    (290.0, hex(0x58, 0x26, 0x34)),
    (480.0, hex(0x3A, 0x1A, 0x29)),
    (730.0, hex(0x23, 0x11, 0x1D)),
    (1060.0, hex(0x13, 0x0A, 0x12)),
];
/// Lit word quads (kit x0..x1, darkness stage in ms): n, u, v, ı (the dot), o.
const SPLASH_WORD_QUADS: [(f32, f32, f32); 5] = [
    (438.0, 688.0, 0.0),
    (723.0, 924.0, 12.0),
    (949.0, 1146.0, 24.0),
    (1173.0, 1231.0, 48.0),
    (1266.0, 1482.0, 36.0),
];

const fn hex(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

fn splash_span(now: f32, start: f32, dur: f32) -> f32 {
    crate::motion::out_cubic((now - start) / dur)
}

/// Decode the splash kit once; a missing or broken file still goes straight to Home.
fn load_splash_kit() -> Option<u32> {
    let bytes = std::fs::read(nuvio_base::paths::in_app_dir("splash-kit.png")).ok()?;
    let (w, h, rgba) = nuvio_gfx::img::img_decode_owned(&bytes)?;
    if w != SPLASH_KIT_W as u32 || h != SPLASH_KIT_H as u32 {
        return None;
    }
    Some(nuvio_render::upload_art(&rgba, w, h))
}

fn splash_dip(t: f32) -> f32 {
    let s = ((t - crate::motion::SPLASH_LAND_MS as f32) / crate::motion::SPLASH_SETTLE_MS as f32)
        .clamp(0.0, 1.0);
    (std::f32::consts::PI * s).sin() * (1.0 - s) / 0.58
}

/// Lamp centre x, centre y, width, height at splash time `t`.
fn splash_lamp_at(t: f32) -> (f32, f32, f32, f32) {
    let leap_at = crate::motion::SPLASH_LEAP_AT_MS as f32;
    let leap = crate::motion::SPLASH_LEAP_MS as f32;
    let s = ((t - leap_at) / leap).clamp(0.0, 1.0);
    let up = SPLASH_START.1 - SPLASH_APEX;
    let down = SPLASH_PERCH.1 - SPLASH_APEX;
    let top = up.sqrt() / (up.sqrt() + down.sqrt());
    let x = SPLASH_START.0 + (SPLASH_PERCH.0 - SPLASH_START.0) * s;
    let y = SPLASH_APEX + up * ((s - top) / top).powi(2);
    let q = crate::motion::in_out_cubic(
        (t - crate::motion::SPLASH_STILL_MS as f32)
            / (crate::motion::SPLASH_LEAP_AT_MS as f32 - crate::motion::SPLASH_STILL_MS as f32),
    ) * (1.0 - crate::motion::out_cubic((t - leap_at) / 80.0));
    let w = 2.0 * SPLASH_LAMP_R * (1.0 + 0.07 * q);
    let h = 2.0 * SPLASH_LAMP_R * (1.0 - 0.11 * q);
    let y = y + (2.0 * SPLASH_LAMP_R - h) / 2.0 + 9.0 * splash_dip(t);
    (x, y, w, h)
}

fn splash_strength_at(t: f32) -> f32 {
    let still = crate::motion::SPLASH_STILL_MS as f32;
    let leap_at = crate::motion::SPLASH_LEAP_AT_MS as f32;
    let breath = 0.10 * crate::motion::in_out_cubic((t - still) / (leap_at - still));
    let k = crate::motion::in_out_cubic((t - leap_at) / crate::motion::SPLASH_LEAP_MS as f32);
    (SPLASH_NIGHT_STRENGTH - breath) + (SPLASH_LIT_STRENGTH - (SPLASH_NIGHT_STRENGTH - breath)) * k
}

fn splash_disc(p: Painter, x: f32, y: f32, r: f32, col: [f32; 3]) {
    if r > 0.5 {
        let c = [col[0], col[1], col[2], 1.0];
        p.rect(Rect::new(x - r, y - r, 2.0 * r, 2.0 * r), r, c, c, 0.0);
    }
}

fn splash_part(
    p: Painter,
    tex: u32,
    src_y: f32,
    src_h: f32,
    screen_y: f32,
    tint: [f32; 4],
    cols: (f32, f32),
) {
    let (x0, x1) = cols;
    let w = x1 - x0;
    let uv = [
        x0 / SPLASH_KIT_W,
        src_y / SPLASH_KIT_H,
        w / SPLASH_KIT_W,
        src_h / SPLASH_KIT_H,
    ];
    p.tex_uv(tex, uv, Rect::new(x0, screen_y, w, src_h), 0.0, tint);
}

/// Draw the splash picture without the lamp. `light` is the flying lamp's (centre x, centre y,
/// half its longer side) during the exit; `e` is ms since the release.
fn splash_scene(p: Painter, tex: u32, t: f32, e: f32, light: Option<(f32, f32, f32)>) {
    let land = crate::motion::SPLASH_LAND_MS as f32;
    let dark = crate::motion::SPLASH_EXIT_DARK_MS as f32;
    let left = 1.0 - crate::motion::in_out_cubic(e / dark);
    let (lx, ly, skip_below) = match light {
        Some((x, y, half)) => (x, y, Some(half)),
        None => {
            let lamp = splash_lamp_at(t);
            (lamp.0, lamp.1, None)
        }
    };
    if t < land {
        // Night: rings of light seen only through the holes of a black plate.
        let k = splash_strength_at(t) * left;
        p.clip(Rect::new(0.0, 460.0, SPLASH_KIT_W, 250.0));
        let base = [
            SPLASH_LIGHT_BASE[0] * left,
            SPLASH_LIGHT_BASE[1] * left,
            SPLASH_LIGHT_BASE[2] * left,
            1.0,
        ];
        p.rect(
            Rect::new(0.0, 460.0, SPLASH_KIT_W, 250.0),
            0.0,
            base,
            base,
            0.0,
        );
        for i in (0..5).rev() {
            splash_disc(p, lx, ly, SPLASH_REACH[i] * k, SPLASH_LIGHT[i]);
        }
        p.clip_clear();
        splash_part(
            p,
            tex,
            0.0,
            250.0,
            460.0,
            [1.0, 1.0, 1.0, 1.0],
            (0.0, SPLASH_KIT_W),
        );
        return;
    }
    // Lit: the ready-lit word over the sky opening behind it in flat dusk rings.
    p.clip(Rect::new(0.0, 0.0, SPLASH_KIT_W, 710.0));
    let step = crate::motion::SPLASH_OPEN_STEP_MS as f32;
    let open = crate::motion::SPLASH_OPEN_MS as f32;
    for i in (0..5).rev() {
        let r = (SPLASH_LAMP_R * 0.9
            + (SPLASH_SKY[i].0 - SPLASH_LAMP_R * 0.9)
                * splash_span(t, land + i as f32 * step, open))
            * left;
        if skip_below.is_none_or(|below| r > below) {
            splash_disc(p, lx, ly, r, SPLASH_SKY[i].1);
        }
    }
    let dawn = splash_span(t, land, crate::motion::SPLASH_DAWN_MS as f32);
    let ridge_tint = [dawn * left, dawn * left, dawn * left, 1.0];
    splash_part(
        p,
        tex,
        504.0,
        116.0,
        548.0 + 28.0 * (1.0 - dawn),
        ridge_tint,
        (0.0, SPLASH_KIT_W),
    );
    splash_part(
        p,
        tex,
        622.0,
        106.0,
        604.0 + 16.0 * (1.0 - dawn),
        ridge_tint,
        (0.0, SPLASH_KIT_W),
    );
    let dip = splash_dip(t);
    for &(x0, x1, dark_at) in &SPLASH_WORD_QUADS {
        let fade = 1.0 - crate::motion::out_cubic((e - dark_at) / 110.0);
        if fade <= 0.004 {
            continue;
        }
        let y = if x0 == SPLASH_POST_QUAD {
            460.0 + 9.0 * dip
        } else {
            460.0
        };
        splash_part(p, tex, 252.0, 250.0, y, [1.0, 1.0, 1.0, fade], (x0, x1));
    }
    let front_tint = [left, left, left, 1.0];
    splash_part(p, tex, 730.0, 240.0, 470.0, front_tint, (0.0, SPLASH_KIT_W));
    p.clip_clear();
}

fn splash_draw_lamp(p: Painter, t: f32, a: f32) {
    if a <= 0.004 {
        return;
    }
    let (x, y, w, h) = splash_lamp_at(t);
    let fire = fire();
    let c = [fire[0], fire[1], fire[2], a];
    p.rect(
        Rect::new(x - w / 2.0, y - h / 2.0, w, h),
        w.min(h) / 2.0,
        c,
        c,
        0.0,
    );
}

fn splash_has_content(shared: &Shared) -> bool {
    let model = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    !model.home.items.is_empty()
        || !model.home.series.is_empty()
        || !model.history_items.is_empty()
        || !model.home_shelves.is_empty()
}

fn splash_exit(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    now: u32,
    tex: u32,
    t: f32,
    elapsed: u32,
) {
    let reduced = crate::prefs::motion_mode().reduced();
    if reduced {
        let e = elapsed as f32;
        let half = crate::motion::SPLASH_REDUCED_MS as f32;
        if e < half {
            let fp = p.rgb(1.0 - e / half);
            splash_scene(fp, tex, 0.0, 0.0, None);
            splash_draw_lamp(fp, 0.0, 1.0);
        } else {
            let g = ((e - half) / half).clamp(0.0, 1.0);
            if g > 0.004 {
                draw_page(p.rgb(g), shared, state, now, true, true);
            }
        }
        return;
    }
    let e = elapsed as f32;
    let dark = crate::motion::SPLASH_EXIT_DARK_MS as f32;
    if !splash_has_content(shared) {
        if e < dark {
            splash_scene(p, tex, t, e, None);
            splash_draw_lamp(p, t, 1.0 - crate::motion::in_out_cubic(e / dark));
        } else {
            let g = splash_span(e, dark, crate::motion::SPLASH_EXIT_HOME_MS as f32);
            if g > 0.004 {
                draw_page(p.rgb(g), shared, state, now, true, true);
            }
        }
        return;
    }
    let (lx, ly, w, h) = splash_lamp_at(t);
    let (bx, by, _, _) = splash_lamp_at(t - 8.0);
    let leap_at = crate::motion::SPLASH_LEAP_AT_MS as f32;
    let land = crate::motion::SPLASH_LAND_MS as f32;
    let flight = crate::motion::LAUNCH_MS as f32;
    let mut x = lx;
    let mut y = ly;
    if t > leap_at && t < land {
        // Carry the leap's own speed into the flight: the lamp bends toward the card.
        let carry = 120.0 * crate::motion::out_cubic(e / flight);
        x += (lx - bx) / 8.0 * carry;
        y += (ly - by) / 8.0 * carry;
    }
    let bar_target = state.bar_focus.map(|index| {
        let (cx, pw) = nav_pill_geometry(index);
        Rect::new(cx - pw * 0.5, LINE_Y - LINE_PILL_H * 0.5, pw, LINE_PILL_H)
    });
    let (target, target_radius, drained) = match bar_target {
        Some(rect) => (rect, LINE_PILL_H * 0.5, 0.0),
        None => (
            Rect::new(96.0, 672.0, 720.0, 324.0),
            28.0,
            ((e - 60.0) / 140.0).clamp(0.0, 1.0),
        ),
    };
    let fly = crate::motion::in_out_cubic(e / flight);
    let from = Rect::new(x - w / 2.0, y - h / 2.0, w, h);
    let rect = lerp_rect(from, target, fly);
    let r = w.min(h) / 2.0 + (target_radius - w.min(h) / 2.0) * fly;
    if e < dark {
        let light = (
            rect.x + rect.w / 2.0,
            rect.y + rect.h / 2.0,
            rect.w.max(rect.h) / 2.0,
        );
        splash_scene(p, tex, t, e, Some(light));
    } else {
        // Home leaves its own ring out until the lamp has become it.
        let g = splash_span(e, dark, crate::motion::SPLASH_EXIT_HOME_MS as f32);
        if g > 0.004 {
            draw_page(p.rgb(g), shared, state, now, true, false);
        }
    }
    let fire = fire();
    if drained < 0.996 {
        let c = [fire[0], fire[1], fire[2], 1.0 - drained];
        p.rect(rect, r, c, c, 0.0);
    }
    if drained > 0.004 {
        p.rring(rect, r, 4.0, [fire[0], fire[1], fire[2], drained]);
    }
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rect::new(l(a.x, b.x), l(a.y, b.y), l(a.w, b.w), l(a.h, b.h))
}

pub fn draw(p: Painter, shared: &Shared, state: &mut State, now: u32, draw_bar: bool) {
    state.now_ms = now;
    if !state.splash_done {
        if state.splash_start.is_none() {
            match load_splash_kit() {
                Some(tex) => {
                    state.splash_tex = Some(tex);
                    state.splash_start = Some(now);
                    state.splash_last = None;
                    state.splash_t = 0;
                    if state.splash_release.is_some() {
                        state.splash_release = Some(now);
                    }
                }
                None => state.splash_done = true,
            }
        }
        if !state.splash_done {
            let start = state.splash_start.unwrap_or(now);
            // Count splash time only on actually drawn frames, at most 50 ms a frame: a stall
            // delays the leap instead of skipping it. Freeze the picture once released.
            if state.splash_release.is_none() {
                if let Some(last) = state.splash_last {
                    let dt = now.wrapping_sub(last).min(50);
                    state.splash_t = state.splash_t.saturating_add(dt);
                }
            }
            state.splash_last = Some(now);
            let tex = state.splash_tex.unwrap_or(0);
            let reduced = crate::prefs::motion_mode().reduced();
            if state.splash_release.is_none() {
                state.upload_pending();
                let (ready, error) = {
                    let model = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let items = row_items(&model, state.row);
                    let ready = items
                        .first()
                        .is_some_and(|item| state.art.has_plate(&item.id));
                    (ready, model.home.error.is_some())
                };
                // Fast launches wait for the lamp to land before Home replaces it.
                let landed = reduced || state.splash_t >= crate::motion::SPLASH_LAND_MS;
                if (ready && landed)
                    || error
                    || now.wrapping_sub(start) >= crate::motion::SPLASH_HOLD_LIMIT_MS
                {
                    state.splash_release = Some(now);
                }
            }
            if let Some(released) = state.splash_release {
                let elapsed = now.wrapping_sub(released);
                let total = if reduced {
                    crate::motion::SPLASH_REDUCED_MS * 2
                } else {
                    crate::motion::SPLASH_EXIT_MS
                };
                if elapsed >= total {
                    state.splash_done = true;
                    if let Some(tex) = state.splash_tex.take() {
                        nuvio_gfx::gfx::delete_tex(tex);
                    }
                    crate::profile::mark("home: splash done");
                } else {
                    let t = state.splash_t.min(crate::motion::SPLASH_END_MS) as f32;
                    splash_exit(p, shared, state, now, tex, t, elapsed);
                    return;
                }
            } else {
                if reduced {
                    splash_scene(p, tex, 0.0, 0.0, None);
                    splash_draw_lamp(p, 0.0, 1.0);
                } else {
                    let t = state.splash_t.min(crate::motion::SPLASH_END_MS) as f32;
                    splash_scene(p, tex, t, 0.0, None);
                    splash_draw_lamp(p, t, 1.0);
                }
                return;
            }
        }
    }
    draw_page(p, shared, state, now, draw_bar, true);
}

/// Whether the Home page chrome (top bar) should be drawn yet (not during the launch splash).
pub fn chrome_visible(state: &State) -> bool {
    state.splash_done
}

fn draw_home_sliver(p: Painter, shared: &Shared, state: &mut State) {
    let sliver: Option<MetaPreview> = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let items = row_items(&model, state.row);
        let focus = state.row_focus[state.row.min(5)].min(items.len().saturating_sub(1));
        if focus > 0 {
            items.get(focus - 1).cloned()
        } else {
            None
        }
    };
    if let Some(prev) = sliver.as_ref() {
        let r = Rect::new(0.0, 588.0, 60.0, 324.0);
        p.rect(
            r,
            18.0,
            with_alpha(ink(0), 0.92),
            with_alpha(ink(0), 0.92),
            0.0,
        );
        if let Some(tex) = state.art.touch_plate(&prev.id) {
            p.tex_uv(
                tex,
                [0.722, 0.0, 0.278, 1.0],
                r,
                18.0,
                [0.72, 0.72, 0.72, 1.0],
            );
        }
        p.rring(r, 18.0, 1.2, with_alpha(CREAM, 0.10));
    }
}

fn draw_home_next_shelf(p: Painter, shared: &Shared, state: &mut State) {
    let next_row: Option<Vec<MetaPreview>> = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let next = state.row + 1;
        if next < home_rows(&model) {
            Some(row_items(&model, next).iter().take(7).cloned().collect())
        } else {
            None
        }
    };
    if let Some(items) = next_row {
        queue_posters(shared.clone(), items.clone());
        p.clip(Rect::new(0.0, 992.0, W, 88.0));
        for (i, item) in items.iter().enumerate() {
            let rect = Rect::new(96.0 + i as f32 * 252.0, 992.0, 216.0, 324.0);
            p.rect(
                rect,
                22.0,
                with_alpha(ink(0), 0.9),
                with_alpha(ink(0), 0.9),
                0.0,
            );
            if let Some(tex) = state.art.touch_plate(&item.id) {
                if !p.tex_rest(tex, rect, 22.0) {
                    p.tex(tex, rect, 22.0, [0.45, 0.45, 0.45, 1.0]);
                }
            }
        }
        p.clip_clear();
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
fn draw_page(p: Painter, shared: &Shared, state: &mut State, now: u32, draw_bar: bool, ring: bool) {
    state.now_ms = now;
    state.upload_pending();
    // Dynamic palette: the focused title's artwork colour becomes the interface accent.
    set_accent(accent_of(&focused_id(shared, state)).unwrap_or(FIRE_DEFAULT));

    let active = state.row_focus[0];
    let _ = active;
    let view = focus_view(shared, state);
    let model_error = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .home
        .error
        .clone();
    let loading = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .home
        .loading;

    draw_backdrop(p, state, now, &view);

    // Top bar above the valley but in its own band (never over the hero picture).
    if draw_bar {
        top_bar(p, state.bar_focus);
    }

    let Some(view) = view else {
        let msg = if let Some(error) = model_error.as_deref() {
            error.to_string()
        } else if loading {
            "Loading popular titles…".to_string()
        } else {
            "Nothing to show yet".to_string()
        };
        text_vcenter(p, &msg, W * 0.5, 760.0, 36, SAND, 1, FACE_MED);
        return;
    };

    // Re-queue any visible poster whose GPU texture was evicted from the bounded cache.
    {
        let missing = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let items = row_items(&model, state.row);
            let focus = state.row_focus[state.row.min(5)].min(items.len().saturating_sub(1));
            let mut out = Vec::new();
            if let Some(item) = items.get(focus) {
                if !state.art.has_plate(&item.id) {
                    out.push(item.clone());
                }
                for item in items.iter().skip(focus + 1).take(5) {
                    if !state.art.has_plate(&item.id) {
                        out.push(item.clone());
                    }
                }
            }
            out
        };
        if !missing.is_empty() {
            queue_posters_focus(shared.clone(), missing);
        }
    }

    // Row title at y 556: the open slot runs 588..912, leaving the top strip of the next shelf's
    // posters visible below the shelf name.
    text_vcenter(p, &view.row_label, 96.0, 556.0, 32, CREAM, 0, FACE_BOLD);

    draw_home_sliver(p, shared, state);

    // Open card (fixed left slot). Poster is flush at 216x324; the single focus ring wraps the
    // whole card.
    let bar_active = state.bar_focus.is_some();
    let card = Rect::new(96.0, 588.0, 720.0, 324.0);
    let glow = ring.then(|| if bar_active { CREAM } else { fire() });
    glass(p, card, 28.0, true, glow);

    // Focused poster: flush left, full colour, no inner ring.
    let poster = Rect::new(96.0, 588.0, 216.0, 324.0);
    let focused_poster = focused_id(shared, state);
    if let Some(full) = state.art.touch_plate(&focused_poster) {
        p.tex(full, poster, 28.0, [1.0, 1.0, 1.0, 1.0]);
    } else {
        p.rect(
            poster,
            28.0,
            with_alpha(ink(0), 1.0),
            with_alpha(ink(0), 1.0),
            0.0,
        );
    }
    if ring {
        if bar_active {
            p.rring(card, 28.0, 3.2, with_alpha(CREAM, 0.86));
        } else {
            p.rring(card, 28.0, 4.0, fire());
        }
    }

    // Card typography, vertically centred on the card's rhythm; every line is fitted to the
    // poster-to-card-edge text column (340..788).
    let tx = MARGIN + 244.0;
    let max_text_w = 448.0;
    let (title, size) = fit_title(&view.title, 38, FACE_BOLD, max_text_w);
    text_vcenter(p, &title, tx, 628.0, size, CREAM, 0, FACE_BOLD);
    let meta = ellipsis_to_fit(&view.meta, 24, FACE_MED, max_text_w);
    text_vcenter(p, &meta, tx, 670.0, 24, SAND, 0, FACE_MED);
    let syn_lines = wrap_lines(&view.synopsis, 24, FACE_MED, max_text_w, 3);
    for (i, line) in syn_lines.iter().enumerate() {
        text_vcenter(p, line, tx, 708.0 + i as f32 * 30.0, 24, SAND, 0, FACE_MED);
    }
    if !view.ends.is_empty() {
        text_vcenter(p, &view.ends, tx, 872.0, 26, CREAM, 0, FACE_BOLD);
    }

    // Resting posters: only the next few items after the focused one are cloned out of the model
    // (cloning the entire row every frame was per-frame string churn).
    let rest_items: Vec<MetaPreview> = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let items = row_items(&model, state.row);
        let focus = state.row_focus[state.row.min(5)].min(items.len().saturating_sub(1));
        items.iter().skip(focus + 1).take(6).cloned().collect()
    };
    let strip_offset = state.strip.pos;
    // Clip to the strip area so a poster entering from the left never overlaps the open card.
    p.clip(Rect::new(852.0, 556.0, W - 852.0, 368.0));
    for (rank, item) in rest_items.iter().enumerate() {
        let x = 852.0 + strip_offset + rank as f32 * 252.0;
        if x >= W {
            break;
        }
        let rect = Rect::new(x, 588.0, 216.0, 324.0);
        if let Some(tex) = state.art.touch_plate(&item.id) {
            if !p.tex_rest(tex, rect, 24.0) {
                p.tex(tex, rect, 24.0, [1.0, 1.0, 1.0, 1.0]);
            }
            p.rring(rect, 24.0, 1.2, with_alpha(CREAM, 0.10));
        } else {
            p.rect(
                rect,
                24.0,
                with_alpha(ink(0), 0.92),
                with_alpha(ink(0), 0.92),
                0.0,
            );
            p.rring(rect, 24.0, 1.2, with_alpha(CREAM, 0.12));
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Show,
                Rect::new(x + 80.0, 830.0, 56.0, 56.0),
                with_alpha(DUST, 0.55),
            );
        }
    }
    p.clip_clear();

    // Next shelf's name at y 958, then the top 88 px of its posters below it.
    if let Some(hint) = view.hint.as_deref() {
        text_vcenter(p, hint, MARGIN, 958.0, 28, SAND, 0, FACE_MED);
    }
    draw_home_next_shelf(p, shared, state);
}

/// Centered confirmation over Home: Stay (safe, focused first) or Leave.
pub fn draw_leave_dialog(p: Painter, leave_choice: bool) {
    let (pane, safe, act) = crate::components::dialog_backdrop(p);
    glass(p, pane, 28.0, true, None);
    text_vcenter(
        p,
        "Leave Nuvio?",
        960.0,
        pane.y + 74.0,
        38,
        CREAM,
        1,
        FACE_BOLD,
    );
    let safe_look = if leave_choice {
        crate::components::Look::Rest
    } else {
        crate::components::Look::Focused
    };
    let act_look = if leave_choice {
        crate::components::Look::Focused
    } else {
        crate::components::Look::Rest
    };
    crate::components::button(p, safe, "Stay", safe_look);
    crate::components::button(p, act, "Leave", act_look);
}

/// Confirmation for clearing play history (Cancel focused first).
pub fn draw_clear_dialog(p: Painter, yes: bool) {
    let (pane, safe, act) = crate::components::dialog_backdrop(p);
    glass(p, pane, 28.0, true, None);
    text_vcenter(
        p,
        "Clear play history?",
        960.0,
        pane.y + 64.0,
        38,
        CREAM,
        1,
        FACE_BOLD,
    );
    text_vcenter(
        p,
        "This removes every resume point",
        960.0,
        pane.y + 108.0,
        24,
        SAND,
        1,
        FACE_MED,
    );
    let safe_look = if yes {
        crate::components::Look::Rest
    } else {
        crate::components::Look::Focused
    };
    let act_look = if yes {
        crate::components::Look::Focused
    } else {
        crate::components::Look::Rest
    };
    crate::components::button(p, safe, "Cancel", safe_look);
    crate::components::button(p, act, "Clear", act_look);
}

/// Lamplight Search: one left pane holds the query field and the 6x6 key grid with a
/// Space/Delete/Clear row; the right side shows the focused result's title/facts and a 4x2
/// poster grid, as in mockup 10.
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legacy draw function; split tracked in docs/QUALITY-BASELINE.md"
)]
pub fn draw_search(p: Painter, shared: &Shared, state: &mut State, focus: Option<u32>) {
    state.upload_pending();
    let (query, loading, error, results, text_mode) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.search_query.clone(),
            model.search_loading,
            model.search_error.clone(),
            model.search_results.clone(),
            model.search_text_mode,
        )
    };

    // Left pane: 30 px inset, 12 px between keys (KEYBOARD-REDESIGN.md).
    let pane = Rect::new(MARGIN, 140.0, 720.0, 892.0);
    glass(p, pane, 28.0, false, None);
    let field = Rect::new(126.0, 170.0, 660.0, 84.0);
    p.rect(
        field,
        20.0,
        [0.0, 0.0, 0.0, 0.35],
        [0.0, 0.0, 0.0, 0.35],
        0.0,
    );
    if text_mode {
        p.rring(field, 20.0, 2.4, FIRE_DEFAULT);
    }
    let qx = 152.0;
    if query.is_empty() {
        text_vcenter(
            p,
            "Search movies and series",
            qx,
            212.0,
            34,
            with_alpha(SAND, 0.55),
            0,
            FACE_MED,
        );
    } else {
        let shown = ellipsis_to_fit(&query, 42, FACE_BOLD, 600.0);
        let shown_w = text_width(&shown, 42, FACE_BOLD);
        text_vcenter(p, &shown, qx, 212.0, 42, CREAM, 0, FACE_BOLD);
        p.rect(
            Rect::new(qx + shown_w + 6.0, 190.0, 3.0, 44.0),
            1.5,
            fire(),
            fire(),
            0.0,
        );
    }

    let key_focus = if state.search_result.is_some() || text_mode {
        None
    } else {
        focus
    };
    let kept_focus = if state.search_result.is_some() {
        focus
    } else {
        None
    };
    let mut fills: Vec<(Rect, f32, [f32; 4], [f32; 4])> =
        Vec::with_capacity(torbox_ui::SEARCH_TILES.len());
    for i in 0..torbox_ui::SEARCH_TILES.len() {
        let r = torbox_ui::search_tile_rect(i);
        if key_focus == Some(i as u32) {
            fills.push((r, 20.0, FIRE_DEFAULT, FIRE_DEFAULT));
        } else {
            fills.push((r, 20.0, [1.0, 0.94, 0.86, 0.10], [1.0, 0.94, 0.86, 0.085]));
        }
    }
    if !p.rect_batch(&fills) {
        for &(r, rad, top, bot) in &fills {
            p.rect(r, rad, top, bot, 0.0);
        }
    }
    for (i, label) in torbox_ui::SEARCH_TILES.iter().enumerate() {
        let r = torbox_ui::search_tile_rect(i);
        let focused = key_focus == Some(i as u32);
        if kept_focus == Some(i as u32) {
            p.rring(
                Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h - 4.0),
                18.0,
                3.0,
                CREAM,
            );
        }
        let single = label.chars().count() == 1;
        text_vcenter(
            p,
            label,
            r.x + r.w * 0.5,
            r.y + r.h * 0.5,
            if single { 36 } else { 28 },
            if focused { INK } else { CREAM },
            1,
            FACE_BOLD,
        );
    }

    // Right side: focused result title/facts, count, and 4x2 poster grid.
    let rx = 852.0;
    if let Some(err) = error.as_deref() {
        if results.is_empty() && !loading {
            let line = ellipsis_to_fit(err, 32, FACE_MED, 984.0);
            text_vcenter(p, &line, rx, 420.0, 32, SAND, 0, FACE_MED);
        }
        return;
    }
    if results.is_empty() {
        if !loading {
            let hint = if query.is_empty() {
                "Search movies and series"
            } else {
                "Nothing matched that search."
            };
            text_vcenter(p, hint, rx, 420.0, 32, SAND, 0, FACE_MED);
        }
        return;
    }
    let result_mode = state.search_result.is_some();
    let selected = state.search_result.unwrap_or(0).min(results.len() - 1);
    let item = &results[selected];
    let (title, size) = fit_title(&item.name, 50, FACE_BOLD, 960.0);
    text_vcenter(p, &title, rx, 178.0, size, CREAM, 0, FACE_BOLD);
    let year = item
        .release_info
        .as_deref()
        .or(item.released.as_deref())
        .filter(|v| !v.is_empty())
        .unwrap_or("");
    let mut facts = Vec::new();
    if let Some(rating) = item.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
        facts.push(format!("\u{2605} {rating}"));
    }
    if !year.is_empty() {
        facts.push(year.chars().take(4).collect::<String>());
    }
    if let Some(runtime) = item.runtime.clone() {
        if !runtime.is_empty() {
            facts.push(runtime);
        }
    }
    if !item.genres.is_empty() {
        facts.push(
            item.genres
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    let facts_line = ellipsis_to_fit(&facts.join("  \u{b7}  "), 28, FACE_MED, 960.0);
    text_vcenter(p, &facts_line, rx, 230.0, 28, SAND, 0, FACE_MED);
    let count = if loading {
        "Searching\u{2026}".to_string()
    } else if results.len() == 1 {
        "1 result".to_string()
    } else {
        format!("{} results", results.len())
    };
    text_vcenter(p, &count, rx, 298.0, 26, SAND, 0, FACE_MED);

    // 4 columns x 2 visible rows; rows scroll by one when selection leaves the window.
    let grid = crate::components::Grid::RESULTS;
    const COLS: usize = 4;
    let start_row = grid.start_row(selected, results.len());
    let now = state.now_ms;
    state.sync_grid_scroll(3, start_row, grid.row_pitch, now);
    let scroll_animating = state.grid_scroll.pos != 0.0 || state.grid_scroll.vel != 0.0;
    let offset = state.grid_scroll.pos;
    let first_row = if scroll_animating {
        start_row.saturating_sub(1)
    } else {
        start_row
    };
    let rows = if scroll_animating { 4 } else { 2 };
    let start = first_row * COLS;
    let mut missing: Vec<MetaPreview> = results
        .iter()
        .skip(start)
        .take(COLS * rows)
        .filter(|r| !state.art.has_plate(&r.id))
        .cloned()
        .collect();
    if let Some(pos) = results
        .get(selected)
        .and_then(|focused| missing.iter().position(|item| item.id == focused.id))
    {
        let focus = missing.remove(pos);
        missing.insert(0, focus);
    }
    if !missing.is_empty() {
        queue_posters_focus(shared.clone(), missing);
    }
    p.clip(Rect::new(0.0, 332.0, W, H - 332.0));
    for slot in 0..(COLS * rows) {
        let i = start + slot;
        let Some(entry) = results.get(i) else {
            break;
        };
        let poster = grid.rect(i, start_row, offset);
        let focused = i == selected;
        if let Some(tex) = state.art.touch_plate(&entry.id) {
            if focused || !p.tex_rest(tex, poster, 22.0) {
                p.tex(tex, poster, 22.0, [1.0, 1.0, 1.0, 1.0]);
            }
        } else {
            p.rect(
                poster,
                22.0,
                [0.13, 0.11, 0.12, 1.0],
                [0.10, 0.085, 0.095, 1.0],
                0.0,
            );
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Show,
                Rect::new(poster.x + 80.0, poster.y + 134.0, 56.0, 56.0),
                with_alpha(DUST, 0.55),
            );
            text_vcenter(
                p,
                &ellipsis_to_fit(&entry.name, 24, FACE_BOLD, 190.0),
                poster.x + 12.0,
                poster.y + 290.0,
                24,
                SAND,
                0,
                FACE_BOLD,
            );
        }
        if focused {
            let outer = Rect::new(
                poster.x - 8.0,
                poster.y - 8.0,
                poster.w + 16.0,
                poster.h + 16.0,
            );
            let ring_col = if result_mode { fire() } else { CREAM };
            p.rring(outer, 26.0, 5.0, ring_col);
        } else {
            p.rring(poster, 22.0, 1.2, with_alpha(CREAM, 0.10));
        }
    }
    p.clip_clear();
}

fn parse_runtime_minutes(value: &str) -> Option<u32> {
    let lower = value.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if let Some((h, rest)) = lower.split_once('h') {
        let hours: u32 = h.trim().parse().ok()?;
        let mins: u32 = rest
            .trim()
            .trim_end_matches('m')
            .trim()
            .parse()
            .unwrap_or(0);
        let total = hours * 60 + mins;
        return (total > 0).then_some(total);
    }
    let first = lower.split_whitespace().next()?;
    let mins: u32 = first.parse().ok()?;
    (mins > 0).then_some(mins)
}

fn runtime_label(mins: u32) -> String {
    if mins >= 60 {
        format!("{}h {:02}m", mins / 60, mins % 60)
    } else {
        format!("{mins}m")
    }
}

/// The Detail sheet glass: same recipe as `glass` with the heavier alpha the lower sheet
/// needs over bright backdrops.
/// Draw a small pill label.
fn pill(p: Painter, r: Rect, fill: [f32; 4], label: &str, color: [f32; 4], size: c_int) {
    p.rect(r, r.h * 0.5, fill, fill, 0.0);
    text_vcenter(
        p,
        label,
        r.x + r.w * 0.5,
        r.y + r.h * 0.5,
        size,
        color,
        1,
        FACE_BOLD,
    );
}

fn month_day_year(date: &str) -> Option<String> {
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() < 3 {
        return None;
    }
    let year: i32 = parts[0].parse().ok()?;
    let month: usize = parts[1].parse().ok()?;
    let day: u32 = parts[2].parse().ok()?;
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let month_name = MONTHS.get(month.saturating_sub(1))?;
    Some(format!("{month_name} {day}, {year}"))
}

fn episode_runtime_label(meta: &Meta) -> String {
    meta.runtime
        .as_deref()
        .and_then(parse_runtime_minutes)
        .map(runtime_label)
        .unwrap_or_default()
}

fn show_episode_date<'a>(meta: &'a Meta, video: &'a nuvio_data::Video) -> Option<&'a str> {
    let date = video.released.as_deref()?.trim();
    if date.len() < 10 {
        return None;
    }
    let show_start = meta
        .released
        .as_deref()
        .or(meta.release_info.as_deref())
        .map(|s| s.trim())
        .filter(|s| s.len() >= 4);
    if let Some(start) = show_start {
        let sd: String = start.chars().take(10).collect();
        if sd.len() == 10 && date < sd.as_str() {
            return None;
        }
        if sd.len() == 4 && date.len() >= 4 && &date[..4] < sd.as_str() {
            return None;
        }
    }
    Some(date)
}

fn draw_detail_icon(
    p: Painter,
    icon: nuvio_ui::icons::Icon,
    cx: f32,
    cy: f32,
    size: f32,
    ink: [f32; 4],
) {
    nuvio_ui::icons::draw(
        p,
        icon,
        Rect::new(cx - size * 0.5, cy - size * 0.5, size, size),
        ink,
    );
}

fn detail_wash(alpha: f32) -> [f32; 4] {
    [1.0, 0.94, 0.86, alpha]
}

fn detail_button_width(label: &str, detail: &str) -> f32 {
    let mut w = 70.0 + text_width(label, 28, FACE_BOLD) + 32.0;
    if !detail.is_empty() {
        w += 12.0 + text_width(detail, 26, FACE_MED);
    }
    w
}

#[allow(clippy::too_many_arguments)]
fn draw_detail_button(
    p: Painter,
    r: Rect,
    label: &str,
    detail: &str,
    icon: nuvio_ui::icons::Icon,
    focused: bool,
    enabled: bool,
    emphasis: f32,
    icon_only: bool,
    icon_scale: f32,
) {
    let cy = r.y + r.h * 0.5;
    let (ink, detail_ink) = if focused && enabled {
        p.rect(r, r.h * 0.5, fire(), fire(), 0.0);
        (INK, INK)
    } else if !enabled {
        p.rect(r, r.h * 0.5, detail_wash(0.05), detail_wash(0.05), 0.0);
        (with_alpha(CREAM, 0.36), with_alpha(CREAM, 0.36))
    } else {
        p.rect(
            r,
            r.h * 0.5,
            detail_wash(emphasis),
            detail_wash(emphasis),
            0.0,
        );
        (CREAM, SAND)
    };
    if icon_only {
        draw_detail_icon(p, icon, r.x + r.w * 0.5, cy, 34.0 * icon_scale, ink);
        return;
    }
    draw_detail_icon(p, icon, r.x + 42.0, cy, 34.0 * icon_scale, ink);
    text_vcenter(p, label, r.x + 70.0, cy, 28, ink, 0, FACE_BOLD);
    if !detail.is_empty() {
        let dx = r.x + 70.0 + text_width(label, 28, FACE_BOLD) + 12.0;
        text_vcenter(p, detail, dx, cy, 26, detail_ink, 0, FACE_MED);
    }
}

/// Draw the title logo or the typed fallback anchored so its bottom edge is `bottom`.
/// `logo_w`/`logo_h` bound the official logo; `typed_w` bounds the typed name lines.
#[allow(clippy::too_many_arguments)]
fn draw_detail_title(
    p: Painter,
    state: &mut State,
    meta: &Meta,
    now: u32,
    bottom: f32,
    logo_w: f32,
    logo_h: f32,
    typed_w: f32,
) {
    if let Some((tex, w, h)) = state.art.touch_logo(&meta.id) {
        let scale = (logo_w / w as f32).min(logo_h / h as f32).min(1.0);
        let dw = w as f32 * scale;
        let dh = h as f32 * scale;
        p.tex(
            tex,
            Rect::new(96.0, bottom - dh, dw, dh),
            0.0,
            [1.0, 1.0, 1.0, 1.0],
        );
        return;
    }
    let has_logo = meta.logo.as_deref().is_some_and(|v| !v.trim().is_empty());
    if has_logo {
        if state.logo_wait_start.is_none() {
            state.logo_wait_start = Some(now);
        }
        let waited = now.wrapping_sub(state.logo_wait_start.unwrap_or(now));
        if !logo_failed(&meta.id) && logo_is_pending(&meta.id) && waited < 250 {
            return;
        }
    }
    // Typed name: bold 68 down to 56 on one line; below that three lines at 54, 62 apart.
    let (one, size) = fit_title(&meta.name, 68, FACE_BOLD, typed_w);
    if size >= 56 && text_width(&one, size, FACE_BOLD) <= typed_w {
        text_vcenter(
            p,
            &one,
            96.0,
            bottom - size as f32 * 0.38,
            size,
            CREAM,
            0,
            FACE_BOLD,
        );
        return;
    }
    let lines = wrap_lines(&meta.name, 54, FACE_BOLD, typed_w, 3);
    let total = lines.len() as f32;
    for (i, line) in lines.iter().enumerate() {
        let cy = bottom - 26.0 - (total - 1.0 - i as f32) * 62.0;
        text_vcenter(p, line, 96.0, cy, 54, CREAM, 0, FACE_BOLD);
    }
}

fn detail_fact_year(meta: &Meta) -> Option<String> {
    let text = meta.released.as_deref().or(meta.release_info.as_deref())?;
    let year: String = text.chars().take(4).collect();
    (year.len() == 4 && year.chars().all(|c| c.is_ascii_digit())).then_some(year)
}

fn detail_rating(p: Painter, meta: &Meta, x: f32, y: f32, max_x: f32) -> f32 {
    let Some(rating) = meta.imdb_rating.as_deref().filter(|v| !v.is_empty()) else {
        return x;
    };
    if x + 60.0 > max_x {
        return x;
    }
    draw_detail_icon(
        p,
        nuvio_ui::icons::Icon::Star,
        x + 14.0,
        y,
        28.0,
        [1.0, 0.867, 0.651, 1.0],
    );
    text_vcenter(p, rating, x + 34.0, y, 28, CREAM, 0, FACE_BOLD);
    x + 34.0 + text_width(rating, 28, FACE_BOLD) + 18.0
}

fn draw_film_facts(p: Painter, meta: &Meta, y: f32, resume_ms: Option<i64>, max_x: f32) {
    let x = detail_rating(p, meta, 96.0, y, max_x);
    let mut parts: Vec<String> = Vec::new();
    if let Some(year) = detail_fact_year(meta) {
        parts.push(year);
    }
    let runtime_mins = meta.runtime.as_deref().and_then(parse_runtime_minutes);
    if let Some(mins) = runtime_mins {
        parts.push(runtime_label(mins));
    }
    let genres = meta
        .genres
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if !genres.is_empty() {
        parts.push(genres);
    }
    let mut ends = String::new();
    if let (Some(resume), Some(total)) = (resume_ms, runtime_mins) {
        let total_ms = total as i64 * 60_000;
        let remaining = ((total_ms - resume).max(60_000) / 60_000) as u32;
        ends = ends_text(remaining).unwrap_or_default();
    } else if let Some(total) = runtime_mins {
        ends = ends_text(total).unwrap_or_default();
    }
    if !ends.is_empty() {
        parts.push(ends);
    }
    if !parts.is_empty() {
        let line = ellipsis_to_fit(&parts.join(" · "), 28, FACE_MED, (max_x - x).max(80.0));
        text_vcenter(p, &line, x, y, 28, SAND, 0, FACE_MED);
    }
}

fn draw_series_facts(p: Painter, meta: &Meta, y: f32) {
    let mut x = detail_rating(p, meta, 96.0, y, 1824.0);
    let mut parts: Vec<String> = Vec::new();
    if let Some(year) = detail_fact_year(meta) {
        parts.push(year);
    }
    let regular = meta
        .videos
        .iter()
        .filter(|v| v.season.unwrap_or(0) > 0)
        .map(|v| v.season.unwrap_or(0))
        .collect::<HashSet<_>>()
        .len();
    if regular > 0 {
        parts.push(format!(
            "{regular} season{}",
            if regular == 1 { "" } else { "s" }
        ));
    }
    let genres = meta
        .genres
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if !genres.is_empty() {
        parts.push(genres);
    }
    if !parts.is_empty() {
        let line = ellipsis_to_fit(&parts.join(" · "), 28, FACE_MED, 1728.0);
        text_vcenter(p, &line, x, y, 28, SAND, 0, FACE_MED);
    }
    x = 0.0;
    let _ = x;
}

fn draw_film_credits(p: Painter, meta: &Meta, y: f32) {
    let max_x = 1824.0;
    let mut x = 96.0;
    let mut draw_group = |label: &str, names: &[String]| {
        if names.is_empty() || x > max_x {
            return;
        }
        let lw = text_width(label, 26, FACE_MED);
        if x + lw > max_x {
            return;
        }
        text_vcenter(p, label, x, y, 26, SAND, 0, FACE_MED);
        x += lw + 8.0;
        for (i, name) in names.iter().enumerate() {
            let sep = if i == 0 { "" } else { ", " };
            let piece = format!("{sep}{name}");
            let pw = text_width(&piece, 26, FACE_BOLD);
            if x + pw > max_x - 32.0 {
                break;
            }
            text_vcenter(p, &piece, x, y, 26, CREAM, 0, FACE_BOLD);
            x += pw;
        }
        x += 32.0;
    };
    let directors: Vec<String> = meta.director.iter().take(3).cloned().collect();
    draw_group("Directed by", &directors);
    let cast: Vec<String> = meta.cast.iter().take(3).cloned().collect();
    draw_group("With", &cast);
}

fn detail_fade(p: Painter, stops: &[(f32, f32)]) {
    for pair in stops.windows(2) {
        let (y0, a0) = pair[0];
        let (y1, a1) = pair[1];
        p.rect(
            Rect::new(0.0, y0, W, y1 - y0),
            0.0,
            [0.0, 0.0, 0.0, a0],
            [0.0, 0.0, 0.0, a1],
            0.0,
        );
    }
}

struct DetailRowInputs {
    play_label: String,
    play_detail: String,
    play_icon: nuvio_ui::icons::Icon,
    play_enabled: bool,
    library_label: String,
    library_icon: nuvio_ui::icons::Icon,
    library_enabled: bool,
    has_restart: bool,
    source_focusable: bool,
    source_label: String,
    source_detail: String,
    source_count: String,
    source_alert: bool,
}

/// Draw the one bottom button row (Play, Library, Start over, Source). Fills the hit rectangles.
fn pressed_rect(r: Rect, scale: f32) -> Rect {
    if (scale - 1.0).abs() < 0.001 {
        return r;
    }
    let w = r.w * scale;
    let h = r.h * scale;
    Rect::new(r.x + (r.w - w) * 0.5, r.y + (r.h - h) * 0.5, w, h)
}

fn press_scale(state: &State, zone: DetailZone, now: u32) -> f32 {
    if crate::prefs::motion_mode().reduced() {
        return 1.0;
    }
    let Some((pressed_zone, start)) = state.detail_press else {
        return 1.0;
    };
    if pressed_zone != zone {
        return 1.0;
    }
    let elapsed = now.wrapping_sub(start);
    if elapsed < crate::motion::PRESS_DOWN_MS {
        return 1.0 - 0.03 * elapsed as f32 / crate::motion::PRESS_DOWN_MS as f32;
    }
    if elapsed >= crate::motion::PRESS_MS {
        return 1.0;
    }
    let t = (elapsed - crate::motion::PRESS_DOWN_MS) as f32
        / (crate::motion::PRESS_MS - crate::motion::PRESS_DOWN_MS) as f32;
    0.97 + 0.03 * crate::motion::out_cubic(t)
}

fn bookmark_pop_scale(state: &State, now: u32) -> f32 {
    if crate::prefs::motion_mode().reduced() {
        return 1.0;
    }
    let Some(start) = state.library_pop_ms else {
        return 1.0;
    };
    let elapsed = now.wrapping_sub(start);
    if elapsed >= crate::motion::BOOKMARK_POP_MS {
        return 1.0;
    }
    let t = elapsed as f32 / crate::motion::BOOKMARK_POP_MS as f32;
    1.0 + 0.04 * (1.0 - (2.0 * t - 1.0).abs())
}

fn source_list_entrance(state: &State) -> (f32, f32) {
    let reduced = crate::prefs::motion_mode().reduced();
    let ms = if reduced {
        crate::motion::SOURCE_LIST_REDUCED_MS
    } else {
        crate::motion::SOURCE_LIST_MS
    };
    let elapsed = state.now_ms.wrapping_sub(state.detail_sources_ms);
    if !state.detail_sources_open || elapsed >= ms {
        return (1.0, 0.0);
    }
    let t = crate::motion::out_cubic(elapsed as f32 / ms as f32);
    // Round the rise to whole pixels so text/icons stay sharp while the list glides in.
    let rise = if reduced {
        0.0
    } else {
        (12.0 * (1.0 - t)).round()
    };
    (t, rise)
}

/// Draw the one bottom button row (Play, Library, Start over, Source). Fills the hit rectangles.
#[allow(clippy::too_many_arguments)]
#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
fn draw_detail_row(
    p: Painter,
    state: &State,
    bar_focus: Option<usize>,
    zone: DetailZone,
    inputs: &DetailRowInputs,
    hits: &mut DetailHits,
    now: u32,
) {
    const ROW_Y: f32 = 952.0;
    const ROW_H: f32 = 68.0;
    let focus_on = bar_focus.is_none();
    let mut play_detail = inputs.play_detail.clone();
    let mut source_detail = inputs.source_detail.clone();
    let mut play_w = detail_button_width(&inputs.play_label, &play_detail);
    let lib_w = detail_button_width(&inputs.library_label, "");
    let restart_focused = focus_on && zone == DetailZone::Restart && inputs.has_restart;
    let restart_w = if inputs.has_restart {
        if restart_focused {
            detail_button_width("Start over", "")
        } else {
            84.0
        }
    } else {
        0.0
    };
    let source_width = |label: &str, detail: &str, count: &str| -> f32 {
        let mut w = 30.0 + text_width(label, 28, FACE_BOLD);
        if !detail.is_empty() {
            w += 12.0 + text_width(detail, 26, FACE_MED);
        }
        if !count.is_empty() {
            w += 16.0 + text_width(count, 26, FACE_MED);
        }
        w + 18.0 + 28.0 + 26.0
    };
    let mut source_w = if inputs.source_focusable || !inputs.source_label.is_empty() {
        source_width(&inputs.source_label, &source_detail, &inputs.source_count)
    } else {
        0.0
    };
    let left_group =
        |pw: f32, rw: f32| pw + 16.0 + lib_w + if inputs.has_restart { 16.0 + rw } else { 0.0 };
    if inputs.source_focusable {
        let available = 1824.0 - 96.0 - 24.0;
        if left_group(play_w, restart_w) + 16.0 + source_w > available {
            source_detail.clear();
            source_w = source_width(&inputs.source_label, &source_detail, &inputs.source_count);
        }
        if left_group(play_w, restart_w) + 16.0 + source_w > available {
            play_detail.clear();
            play_w = detail_button_width(&inputs.play_label, &play_detail);
        }
    } else if !inputs.source_label.is_empty() {
        let available = 1824.0 - 96.0 - left_group(play_w, restart_w) - 24.0;
        if source_w > available {
            source_detail.clear();
            source_w = source_width(&inputs.source_label, &source_detail, &inputs.source_count);
        }
    }

    // Left group: Play, Library, Start over.
    let play_r = Rect::new(96.0, ROW_Y, play_w, ROW_H);
    let play_focused = focus_on && zone == DetailZone::Play && inputs.play_enabled;
    let play_draw = pressed_rect(play_r, press_scale(state, DetailZone::Play, now));
    draw_detail_button(
        p,
        play_draw,
        &inputs.play_label,
        &play_detail,
        inputs.play_icon,
        play_focused,
        inputs.play_enabled,
        0.24,
        false,
        1.0,
    );
    hits.play = Some(play_r);
    let lib_r = Rect::new(play_r.x + play_r.w + 16.0, ROW_Y, lib_w, ROW_H);
    let lib_focused = focus_on && zone == DetailZone::Library && inputs.library_enabled;
    let lib_draw = pressed_rect(lib_r, press_scale(state, DetailZone::Library, now));
    draw_detail_button(
        p,
        lib_draw,
        &inputs.library_label,
        "",
        inputs.library_icon,
        lib_focused,
        inputs.library_enabled,
        0.14,
        false,
        bookmark_pop_scale(state, now),
    );
    hits.library = Some(lib_r);
    let restart_x = lib_r.x + lib_r.w + 16.0;
    if inputs.has_restart {
        let restart_r = Rect::new(restart_x, ROW_Y, restart_w, ROW_H);
        let restart_draw = pressed_rect(restart_r, press_scale(state, DetailZone::Restart, now));
        draw_detail_button(
            p,
            restart_draw,
            "Start over",
            "",
            nuvio_ui::icons::Icon::Restart,
            restart_focused,
            true,
            0.14,
            !restart_focused,
            1.0,
        );
        hits.restart = Some(restart_r);
    }

    // Right: source button or passive status.
    if inputs.source_focusable {
        let sr = Rect::new(1824.0 - source_w, ROW_Y, source_w, ROW_H);
        let focused = focus_on && zone == DetailZone::SourcesButton;
        let draw_sr = pressed_rect(sr, press_scale(state, DetailZone::SourcesButton, now));
        if focused {
            p.rect(draw_sr, 34.0, fire(), fire(), 0.0);
        } else {
            p.rect(draw_sr, 34.0, detail_wash(0.14), detail_wash(0.14), 0.0);
        }
        let main = if focused { INK } else { CREAM };
        let sub = if focused { INK } else { SAND };
        let cy = draw_sr.y + draw_sr.h * 0.5;
        let mut x = draw_sr.x + 30.0;
        if inputs.source_alert {
            draw_detail_icon(p, nuvio_ui::icons::Icon::Alert, x + 13.0, cy, 28.0, main);
            x += 34.0;
        }
        text_vcenter(p, &inputs.source_label, x, cy, 28, main, 0, FACE_BOLD);
        x += text_width(&inputs.source_label, 28, FACE_BOLD);
        if !source_detail.is_empty() {
            x += 12.0;
            text_vcenter(p, &source_detail, x, cy, 26, sub, 0, FACE_MED);
            x += text_width(&source_detail, 26, FACE_MED);
        }
        if !inputs.source_count.is_empty() {
            x += 16.0;
            text_vcenter(p, &inputs.source_count, x, cy, 26, sub, 0, FACE_MED);
        }
        draw_detail_icon(
            p,
            nuvio_ui::icons::Icon::ChevronUp,
            draw_sr.x + draw_sr.w - 40.0,
            cy,
            28.0,
            main,
        );
        hits.source = Some(sr);
    } else if !inputs.source_label.is_empty() {
        let cy = ROW_Y + ROW_H * 0.5;
        let detail = if source_detail.is_empty() {
            String::new()
        } else {
            format!("  {source_detail}")
        };
        let label = if detail.is_empty() {
            inputs.source_label.clone()
        } else {
            format!("{}{}", inputs.source_label, detail)
        };
        let label = ellipsis_to_fit(&label, 26, FACE_MED, 760.0);
        let lw = text_width(&label, 26, FACE_MED);
        let mut x = 1824.0 - lw;
        if inputs.source_alert {
            draw_detail_icon(p, nuvio_ui::icons::Icon::Alert, x - 22.0, cy, 28.0, SAND);
            x -= 44.0;
        }
        text_vcenter(p, &label, x, cy, 26, SAND, 0, FACE_MED);
    }
}

/// Quality filter chips across the top of the source pane (All + each picture quality).
fn draw_source_qualities(
    p: Painter,
    rows: &[torbox_ui::SourceRow],
    active: Option<&str>,
    x: f32,
    y: f32,
) {
    let qualities = crate::torbox_ui::detail_qualities(rows);
    let mut qx = x;
    let labels = std::iter::once((format!("All  {}", rows.len()), active.is_none())).chain(
        qualities.iter().take(3).map(|name| {
            let count = rows.iter().filter(|r| &r.picture == name).count();
            (format!("{name}  {count}"), active == Some(name.as_str()))
        }),
    );
    for (label, is_active) in labels {
        text_vcenter(
            p,
            &label,
            qx,
            y,
            24,
            if is_active { CREAM } else { SAND },
            0,
            FACE_BOLD,
        );
        qx += text_width(&label, 24, FACE_BOLD) + 24.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_detail_source_list(
    p: Painter,
    state: &State,
    rows: &[torbox_ui::SourceRow],
    picked: usize,
    focus_index: usize,
    hits: &mut DetailHits,
) {
    if rows.is_empty() {
        return;
    }
    let (alpha, rise) = source_list_entrance(state);
    let p = p.alpha(alpha).translate(0.0, rise);
    const X: f32 = 1149.0;
    const WIDTH: f32 = 675.0;
    const BOTTOM: f32 = 936.0;
    let visible = rows.len().min(6);
    let height = 56.0 + 16.0 + visible as f32 * 76.0;
    let top = BOTTOM - height;
    let panel = Rect::new(X, top, WIDTH, height);
    p.rect(
        panel,
        28.0,
        [0.078, 0.066, 0.070, 1.0],
        [0.078, 0.066, 0.070, 1.0],
        0.0,
    );
    hits.source_panel = Some(panel);
    let visible_rows = crate::torbox_ui::detail_visible_rows(rows, state.detail_quality.as_deref());
    draw_source_qualities(
        p,
        rows,
        state.detail_quality.as_deref(),
        X + 24.0,
        top + 30.0,
    );
    let focus_pos = visible_rows
        .iter()
        .position(|&i| i == focus_index)
        .unwrap_or(0);
    let shown = visible_rows.len().min(visible);
    let start = focus_pos
        .saturating_sub(2)
        .min(visible_rows.len().saturating_sub(shown));
    for slot in 0..shown {
        let Some(&idx) = visible_rows.get(start + slot) else {
            break;
        };
        let Some(row) = rows.get(idx) else {
            break;
        };
        let r = Rect::new(X + 8.0, top + 64.0 + slot as f32 * 76.0, WIDTH - 16.0, 76.0);
        let focused = idx == focus_index;
        if focused {
            p.rect(r, 22.0, fire(), fire(), 0.0);
        }
        let main = if focused { INK } else { CREAM };
        let sub = if focused { INK } else { SAND };
        let mark_x = r.x + 36.0;
        let cy = r.y + r.h * 0.5;
        if focused {
            draw_detail_icon(p, nuvio_ui::icons::Icon::Play, mark_x, cy, 24.0, main);
        } else if idx == picked {
            draw_detail_icon(p, nuvio_ui::icons::Icon::Check, mark_x, cy, 26.0, main);
        }
        let name = ellipsis_to_fit(&row.picture, 28, FACE_BOLD, 360.0);
        text_vcenter(p, &name, r.x + 72.0, r.y + 25.0, 28, main, 0, FACE_BOLD);
        let detail = ellipsis_to_fit(&row.detail, 24, FACE_MED, 390.0);
        if !detail.is_empty() {
            text_vcenter(p, &detail, r.x + 72.0, r.y + 54.0, 24, sub, 0, FACE_MED);
        }
        if !row.size.is_empty() {
            let size = ellipsis_to_fit(&row.size, 26, FACE_BOLD, 170.0);
            text_vcenter(
                p,
                &size,
                r.x + r.w - 24.0,
                r.y + 27.0,
                26,
                main,
                2,
                FACE_BOLD,
            );
        }
        if idx == 0 {
            text_vcenter(
                p,
                "Best match",
                r.x + r.w - 24.0,
                r.y + 58.0,
                24,
                sub,
                2,
                FACE_MED,
            );
        }
        hits.sources.push((idx, r));
    }
    if rows.len() > 6 {
        let track = Rect::new(1810.0, top + 64.0, 4.0, height - 80.0);
        p.rect(track, 2.0, detail_wash(0.28), detail_wash(0.28), 0.0);
        let thumb_h = ((height - 80.0) * 6.0 / rows.len() as f32).max(24.0);
        let max_start = rows.len().saturating_sub(6).max(1) as f32;
        let thumb_y = top + 64.0 + (height - 80.0 - thumb_h) * (start as f32 / max_start);
        let thumb = Rect::new(1810.0, thumb_y, 4.0, thumb_h);
        p.rect(thumb, 2.0, CREAM, CREAM, 0.0);
    }
}

/// Lamplight Detail v2: the picture fills the screen on true black, words hang from the bottom
/// (film) or top (series), and one bottom row holds Play, Library, Start over and the source.
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
pub fn draw_detail(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    _active: usize,
    bar_focus: Option<usize>,
    now: u32,
) {
    state.now_ms = now;
    state.upload_pending();
    let (
        loading,
        error,
        meta_arc,
        rows,
        seasons,
        stream_loading,
        problem,
        stream_title,
        stream_video_id,
        kind,
        play_note,
        play_error,
        picked,
        play_picked,
        auto_play,
        saved_ids,
    ) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.detail.loading,
            model.detail.error.clone(),
            model.detail.meta.clone(),
            model.detail.rows.clone(),
            model.detail.seasons.clone(),
            model.detail.stream_loading,
            model.detail.stream_problem,
            model.detail.stream_title.clone(),
            model.detail.stream_video_id.clone(),
            model.detail.kind.clone(),
            model.stream_note.clone(),
            model.stream_error.clone(),
            torbox_ui::play_source_index(&model),
            model.detail.picked,
            model.detail.auto_play,
            model
                .saved
                .iter()
                .map(|entry| entry.id.clone())
                .collect::<Vec<_>>(),
        )
    };

    // Pure black page background on true black OLED.
    let black = [0.0, 0.0, 0.0, 1.0];
    p.rect(Rect::new(0.0, 0.0, W, H), 0.0, black, black, 0.0);

    let Some(meta) = meta_arc else {
        let msg = if loading {
            "Loading title"
        } else if error.is_some() {
            "Couldn't load this title"
        } else {
            "Nothing to show"
        };
        text_vcenter(p, msg, 96.0, 900.0, 34, SAND, 0, FACE_MED);
        return;
    };
    let detail_changed = state.ensure_detail(&kind, &meta.id);
    if detail_changed || !state.art.has_plate(&meta.id) || !state.art.has_sky(&meta.id) {
        queue_detail_art(shared, &meta);
    }
    if state.detail_video_id.is_none() {
        if let Some(id) = stream_video_id.as_deref() {
            state.locate_video(&meta, &seasons, id);
        }
    }
    let is_series = kind == "series" || meta.kind == "series";
    let in_library = saved_ids.iter().any(|id| id == &meta.id);
    let zone = state.detail_zone;
    let sources_open = state.detail_sources_open;
    let focus_on = bar_focus.is_none();

    // ---- Full-bleed picture, true black fade and corner shade ----
    if let Some(tex) = state.art.touch_sky(&meta.id) {
        if is_series {
            p.tex_uv(
                tex,
                [0.0, 0.040, 1.0, 0.5463],
                Rect::new(0.0, 0.0, W, 590.0),
                0.0,
                [0.88, 0.88, 0.88, 1.0],
            );
            detail_fade(
                p,
                &[
                    (250.0, 0.0),
                    (360.0, 0.10),
                    (450.0, 0.40),
                    (525.0, 0.78),
                    (590.0, 1.0),
                ],
            );
            p.grad4(
                Rect::new(0.0, 200.0, 1360.0, 390.0),
                [
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.96],
                ],
            );
        } else {
            p.tex_uv(
                tex,
                [0.0, 0.040, 1.0, 0.960],
                Rect::new(0.0, 0.0, W, 1037.0),
                0.0,
                [0.88, 0.88, 0.88, 1.0],
            );
            detail_fade(
                p,
                &[
                    (330.0, 0.0),
                    (470.0, 0.12),
                    (610.0, 0.38),
                    (750.0, 0.64),
                    (890.0, 0.88),
                    (1037.0, 1.0),
                ],
            );
            p.grad4(
                Rect::new(0.0, 220.0, 1360.0, 817.0),
                [
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 0.96],
                ],
            );
        }
    }
    if state.art.has_sky(&meta.id) {
        draw_line_shade(p, &meta.id, 0.88, 1.0);
    }
    // ---- Selected episode / play target ----
    let selected_season = seasons.get(state.detail_season);
    let selected_len = selected_season.map(|s| s.episodes.len()).unwrap_or(0);
    let selected_episode_pos = state.detail_episode.min(selected_len.saturating_sub(1));
    let shown_video = if is_series {
        state
            .selected_video_index(&meta, &seasons)
            .and_then(|idx| meta.videos.get(idx))
            .or_else(|| meta.videos.first())
    } else {
        None
    };
    let focus_episode = zone == DetailZone::Episodes;
    let seasons_zone = zone == DetailZone::Seasons;
    if is_series {
        if let Some(season) = selected_season {
            let mut jobs: Vec<(String, String)> = Vec::new();
            let mut seen_pos: Vec<usize> = Vec::new();
            // Selected episode first (its thumbnail is what the user looks for), then the
            // visible rail window starting at the scroll anchor.
            let window_start = selected_episode_pos
                .saturating_sub(2)
                .min(selected_len.saturating_sub(7));
            let mut order: Vec<usize> = vec![selected_episode_pos];
            order.extend(window_start..(window_start + 7).min(selected_len));
            for pos in order {
                if pos >= selected_len || seen_pos.contains(&pos) {
                    continue;
                }
                seen_pos.push(pos);
                if let Some(&v_idx) = season.episodes.get(pos) {
                    if let Some(video) = meta.videos.get(v_idx) {
                        if let Some(url) = video.thumbnail.as_deref().filter(|u| !u.is_empty()) {
                            jobs.push((video.id.clone(), still_url(url)));
                        }
                    }
                }
            }
            if !jobs.is_empty() {
                queue_stills(shared, jobs);
            }
        }
    }

    let play_video = if is_series {
        stream_video_id
            .as_deref()
            .and_then(|id| meta.videos.iter().find(|v| v.id == id))
            .or(shown_video)
    } else {
        None
    };
    let play_label = if is_series {
        stream_title
            .clone()
            .or_else(|| play_video.map(torbox_ui::episode_short_label))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let play_video_id = play_video.map(|v| v.id.clone());
    let resume = if is_series && play_video_id.is_none() {
        None
    } else {
        crate::history::resume_for(
            &meta.id,
            play_video_id.as_deref(),
            if is_series {
                Some(play_label.as_str())
            } else {
                None
            },
        )
    };
    let selected_not_out = play_video.is_some_and(|v| !torbox_ui::video_is_out(v));
    let runtime_mins = meta.runtime.as_deref().and_then(parse_runtime_minutes);
    let remaining_minutes = runtime_mins.map(|total| {
        if let Some(resume_ms) = resume {
            let total_ms = total as i64 * 60_000;
            ((total_ms - resume_ms).max(60_000) / 60_000) as u32
        } else {
            total
        }
    });
    let no_episodes = is_series && seasons.iter().all(|s| s.episodes.is_empty());
    let title_now = state.now_ms;

    let mut hits = DetailHits::default();

    if is_series {
        // ---- Series: words hang from the top ----
        draw_detail_title(p, state, &meta, title_now, 436.0, 420.0, 150.0, 760.0);
        draw_series_facts(p, &meta, 474.0);

        // Season tabs.
        if seasons.len() <= 1 {
            if let Some(season) = seasons.first() {
                let label = if season.number == 0 {
                    "Specials".to_string()
                } else {
                    format!("Season {}", season.label)
                };
                text_vcenter(p, &label, 96.0, 546.0, 28, SAND, 0, FACE_MED);
            }
        } else {
            let label_w = text_width("Season", 28, FACE_MED);
            text_vcenter(p, "Season", 96.0, 546.0, 28, SAND, 0, FACE_MED);
            let max_right = 1420.0;
            // Window of tabs that fit before x 1420 around the selected season.
            let widths: Vec<f32> = seasons
                .iter()
                .map(|s| {
                    let l = if s.number == 0 {
                        "Specials".to_string()
                    } else {
                        s.label.clone()
                    };
                    (text_width(&l, 28, FACE_BOLD) + 40.0).max(60.0)
                })
                .collect();
            let mut left = state.detail_season;
            let mut right = state.detail_season + 1;
            let mut total_w = widths[state.detail_season];
            loop {
                let mut grew = false;
                if right < seasons.len()
                    && total_w + 8.0 + widths[right] <= max_right - (96.0 + label_w + 18.0)
                {
                    total_w += 8.0 + widths[right];
                    right += 1;
                    grew = true;
                }
                if left > 0
                    && total_w + 8.0 + widths[left - 1] <= max_right - (96.0 + label_w + 18.0)
                {
                    total_w += 8.0 + widths[left - 1];
                    left -= 1;
                    grew = true;
                }
                if !grew {
                    break;
                }
            }
            let tabs: Vec<(usize, String, Rect)> = {
                let mut x = 96.0 + label_w + 18.0;
                let mut tabs = Vec::with_capacity(right.saturating_sub(left));
                for (i, &w) in widths.iter().enumerate().take(right).skip(left) {
                    let Some(season) = seasons.get(i) else {
                        break;
                    };
                    let label = if season.number == 0 {
                        "Specials".to_string()
                    } else {
                        season.label.clone()
                    };
                    tabs.push((i, label, Rect::new(x, 520.0, w, 52.0)));
                    x += w + 8.0;
                }
                tabs
            };
            if let Some(rect) = tabs
                .iter()
                .find(|(i, _, _)| *i == state.detail_season)
                .map(|(_, _, r)| *r)
            {
                let (cx, w) = state.step_season_pill(rect, title_now);
                let pill = Rect::new(cx - w * 0.5, 520.0, w, 52.0);
                if seasons_zone && focus_on {
                    p.rect(pill, 26.0, fire(), fire(), 0.0);
                } else {
                    p.rect(pill, 26.0, detail_wash(0.20), detail_wash(0.20), 0.0);
                }
            }
            for (i, label, r) in &tabs {
                let selected = *i == state.detail_season;
                let focused = seasons_zone && selected && focus_on;
                let color = if focused {
                    INK
                } else if selected {
                    CREAM
                } else {
                    SAND
                };
                text_vcenter(p, label, r.x + r.w * 0.5, 546.0, 28, color, 1, FACE_BOLD);
                hits.seasons.push((*i, *r));
            }
        }
        if !sources_open {
            if let Some(season) = selected_season {
                let note = if seasons_zone {
                    let mut parts = vec![format!(
                        "{} episode{}",
                        selected_len,
                        if selected_len == 1 { "" } else { "s" }
                    )];
                    if let Some(year) = season.year.as_deref() {
                        parts.push(year.to_owned());
                    }
                    parts.join(" · ")
                } else if let Some(video) = play_video.or(shown_video) {
                    if selected_len > 0 {
                        format!(
                            "Episode {} of {}",
                            video.episode.unwrap_or(selected_episode_pos as u32 + 1),
                            selected_len
                        )
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                if !note.is_empty() {
                    text_vcenter(p, &note, 1824.0, 546.0, 26, SAND, 2, FACE_MED);
                }
            }
        }

        if no_episodes {
            text_vcenter(
                p,
                "No episodes listed yet",
                96.0,
                640.0,
                32,
                CREAM,
                0,
                FACE_BOLD,
            );
            text_vcenter(
                p,
                "This show has no episode metadata yet. Search again later.",
                96.0,
                684.0,
                26,
                SAND,
                0,
                FACE_MED,
            );
        } else {
            // ---- Episode rail (5 tiles, 324x182, 1:1 stills) ----
            let show_synopsis = seasons_zone || (zone == DetailZone::Play && resume.is_none());
            if let Some(season) = selected_season {
                let len = season.episodes.len();
                let play_id = stream_video_id.as_deref();
                let visible_slots = if sources_open { 3 } else { 5 };
                let mut anchor = selected_episode_pos;
                if sources_open {
                    if let Some(play_pos) = season.episodes.iter().position(|&vi| {
                        meta.videos
                            .get(vi)
                            .is_some_and(|v| Some(v.id.as_str()) == play_id)
                    }) {
                        anchor = play_pos;
                    }
                }
                let start = anchor
                    .saturating_sub(2)
                    .min(len.saturating_sub(visible_slots));
                for slot in 0..visible_slots {
                    let pos = start + slot;
                    let Some(&v_idx) = season.episodes.get(pos) else {
                        break;
                    };
                    let Some(video) = meta.videos.get(v_idx) else {
                        break;
                    };
                    let x = 96.0 + slot as f32 * 351.0;
                    let r = Rect::new(x, 600.0, 324.0, 182.0);
                    let focused = focus_episode && pos == selected_episode_pos && focus_on;
                    let is_play = play_id == Some(video.id.as_str());
                    let progress = crate::history::episode_progress(&meta.id, &video.id);
                    let watched = progress.as_ref().is_some_and(|p| p.finished);
                    let tint = if focused || is_play {
                        [1.0, 1.0, 1.0, 1.0]
                    } else if watched {
                        [0.52, 0.52, 0.52, 1.0]
                    } else {
                        [0.78, 0.78, 0.78, 1.0]
                    };
                    if let Some(tex) = state.art.touch_still(&video.id) {
                        p.tex(tex, r, 18.0, tint);
                    } else {
                        p.rect(r, 18.0, detail_wash(0.10), detail_wash(0.10), 0.0);
                        let num = format!("{}", video.episode.unwrap_or(pos as u32 + 1));
                        text_vcenter(
                            p,
                            &num,
                            x + 162.0,
                            692.0,
                            64,
                            with_alpha(CREAM, 0.34),
                            1,
                            FACE_BOLD,
                        );
                    }
                    // Soft bottom scrim for the captions: starts lower and is gentler than a
                    // half-tile panel, matched to the still's corner radius so no overlay block
                    // reads as a separate translucent shape.
                    let foot = Rect::new(r.x, r.y + r.h - 76.0, r.w, 76.0);
                    p.rect(foot, 18.0, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.74], 0.0);
                    let num_text = format!("{}", video.episode.unwrap_or(pos as u32 + 1));
                    let cap_y = r.y + 146.0;
                    text_vcenter(p, &num_text, r.x + 16.0, cap_y, 26, CREAM, 0, FACE_BOLD);
                    let num_w = text_width(&num_text, 26, FACE_BOLD);
                    let name = video.display_title().unwrap_or("").to_owned();
                    let name = ellipsis_to_fit(&name, 24, FACE_MED, 288.0 - num_w - 8.0);
                    text_vcenter(
                        p,
                        &name,
                        r.x + 16.0 + num_w + 8.0,
                        cap_y,
                        24,
                        SAND,
                        0,
                        FACE_MED,
                    );
                    if let Some(progress) = progress.as_ref() {
                        if !progress.finished && progress.position_ms >= 15_000 {
                            let frac = if let Some(dur) = progress.duration_ms.filter(|d| *d > 0) {
                                (progress.position_ms as f32 / dur as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            if frac > 0.01 {
                                let bar = Rect::new(r.x + 16.0, r.y + 161.0, r.w - 32.0, 6.0);
                                p.rect(
                                    bar,
                                    3.0,
                                    with_alpha(CREAM, 0.30),
                                    with_alpha(CREAM, 0.30),
                                    0.0,
                                );
                                let fg = Rect::new(bar.x, bar.y, (bar.w * frac).max(6.0), 6.0);
                                p.rect(fg, 3.0, CREAM, CREAM, 0.0);
                            }
                        }
                    }
                    if watched {
                        let disc = Rect::new(r.x + r.w - 52.0, r.y + 12.0, 34.0, 34.0);
                        p.rect(disc, 17.0, CREAM, CREAM, 0.0);
                        draw_detail_icon(
                            p,
                            nuvio_ui::icons::Icon::Check,
                            disc.x + 17.0,
                            disc.y + 17.0,
                            20.0,
                            INK,
                        );
                    }
                    if !torbox_ui::video_is_out(video) {
                        let date = video
                            .released
                            .as_deref()
                            .and_then(month_day_year)
                            .map(|d| format!("Airs {d}"))
                            .unwrap_or_else(|| "Not out yet".to_owned());
                        let label = ellipsis_to_fit(&date, 22, FACE_BOLD, 250.0);
                        let w = text_width(&label, 22, FACE_BOLD) + 28.0;
                        let pr = Rect::new(r.x + 14.0, r.y + 12.0, w, 36.0);
                        pill(p, pr, [0.02, 0.02, 0.03, 0.82], &label, CREAM, 22);
                        p.rring(pr, 18.0, 1.2, with_alpha(CREAM, 0.22));
                    }
                    if focused {
                        let outer = Rect::new(r.x - 9.0, r.y - 9.0, r.w + 18.0, r.h + 18.0);
                        p.rring(outer, 27.0, 5.0, fire());
                    } else if is_play {
                        let outer = Rect::new(r.x - 9.0, r.y - 9.0, r.w + 18.0, r.h + 18.0);
                        p.rring(outer, 27.0, 5.0, CREAM);
                    }
                    hits.episodes.push((pos, r));
                }
            }
            // ---- Series words ----
            if show_synopsis {
                let desc = meta.description.clone().unwrap_or_default();
                let max_w = if sources_open { 960.0 } else { 1648.0 };
                let lines = wrap_lines(&desc, 28, FACE_MED, max_w, 2);
                for (i, line) in lines.iter().enumerate() {
                    text_vcenter(
                        p,
                        line,
                        96.0,
                        826.0 + i as f32 * 38.0,
                        28,
                        CREAM,
                        0,
                        FACE_MED,
                    );
                }
                let cast = meta
                    .cast
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                if !cast.is_empty() {
                    let line = ellipsis_to_fit(&format!("Cast: {cast}"), 26, FACE_MED, max_w);
                    text_vcenter(p, &line, 96.0, 900.0, 26, SAND, 0, FACE_MED);
                }
            } else if let Some(video) = if focus_episode {
                shown_video
            } else {
                play_video.or(shown_video)
            } {
                let max_w = if sources_open { 960.0 } else { 1648.0 };
                let title = video
                    .display_title()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Episode {}", video.episode.unwrap_or(0)));
                let title = ellipsis_to_fit(&title, 32, FACE_BOLD, max_w * 0.62);
                let title_w = text_width(&title, 32, FACE_BOLD);
                text_vcenter(p, &title, 96.0, 826.0, 32, CREAM, 0, FACE_BOLD);
                let mut meta_parts = Vec::new();
                if let Some(date) = show_episode_date(&meta, video) {
                    if let Some(formatted) = month_day_year(date) {
                        meta_parts.push(formatted);
                    }
                }
                let len = episode_runtime_label(&meta);
                if !len.is_empty() {
                    meta_parts.push(len);
                }
                if !meta_parts.is_empty() {
                    let line = ellipsis_to_fit(
                        &meta_parts.join(" · "),
                        26,
                        FACE_MED,
                        (max_w - title_w - 20.0).max(120.0),
                    );
                    text_vcenter(
                        p,
                        &line,
                        96.0 + title_w + 20.0,
                        826.0,
                        26,
                        SAND,
                        0,
                        FACE_MED,
                    );
                }
                let overview = video.overview.as_deref().unwrap_or("");
                if !overview.is_empty() {
                    let lines = wrap_lines(overview, 26, FACE_MED, max_w, 2);
                    for (i, line) in lines.iter().enumerate() {
                        text_vcenter(
                            p,
                            line,
                            96.0,
                            864.0 + i as f32 * 34.0,
                            26,
                            SAND,
                            0,
                            FACE_MED,
                        );
                    }
                }
            }
        }
    } else {
        // ---- Film: words hang from the bottom ----
        let synopsis = meta.description.clone().unwrap_or_default();
        let lines = wrap_lines(&synopsis, 30, FACE_MED, 960.0, 4);
        let n = lines.len().max(3) as f32;
        let first = 846.0 - 42.0 * (n - 1.0);
        draw_detail_title(
            p,
            state,
            &meta,
            title_now,
            first - 96.0,
            420.0,
            150.0,
            960.0,
        );
        draw_film_facts(p, &meta, first - 58.0, resume, 1824.0);
        for (i, line) in lines.iter().enumerate() {
            text_vcenter(
                p,
                line,
                96.0,
                first + i as f32 * 42.0,
                30,
                with_alpha(CREAM, 0.94),
                0,
                FACE_MED,
            );
        }
        draw_film_credits(p, &meta, 900.0);
    }

    // ---- Button row inputs ----
    let (play_label, play_detail, play_icon, play_enabled) = if no_episodes {
        (
            "Check again".to_string(),
            String::new(),
            nuvio_ui::icons::Icon::Restart,
            true,
        )
    } else if stream_loading && auto_play {
        (
            "Starting soon".to_string(),
            "Back cancels".to_string(),
            nuvio_ui::icons::Icon::Play,
            true,
        )
    } else if rows.is_empty() && !stream_loading {
        match problem {
            Some(torbox_ui::StreamProblem::NoAddon) => (
                "Open Settings".to_string(),
                String::new(),
                nuvio_ui::icons::Icon::Restart,
                true,
            ),
            Some(torbox_ui::StreamProblem::Empty) => (
                "Check again".to_string(),
                String::new(),
                nuvio_ui::icons::Icon::Restart,
                true,
            ),
            Some(torbox_ui::StreamProblem::Unreachable)
            | Some(torbox_ui::StreamProblem::BadAnswer) => (
                "Try again".to_string(),
                String::new(),
                nuvio_ui::icons::Icon::Restart,
                true,
            ),
            None => (
                "Check again".to_string(),
                String::new(),
                nuvio_ui::icons::Icon::Restart,
                true,
            ),
        }
    } else if selected_not_out {
        let airs = play_video
            .and_then(|v| v.released.as_deref())
            .and_then(month_day_year)
            .map(|d| format!("Airs {d}"))
            .unwrap_or_else(|| "Not out yet".to_string());
        ("Play".to_string(), airs, nuvio_ui::icons::Icon::Play, false)
    } else if let Some(remaining) = remaining_minutes.filter(|_| resume.is_some()) {
        let left = format!("{} left", runtime_label(remaining));
        if is_series {
            let mut detail = play_label.clone();
            if !detail.is_empty() {
                detail.push_str(" · ");
            }
            detail.push_str(&left);
            (
                "Resume".to_string(),
                detail,
                nuvio_ui::icons::Icon::Play,
                true,
            )
        } else {
            (
                "Resume".to_string(),
                left,
                nuvio_ui::icons::Icon::Play,
                true,
            )
        }
    } else if is_series {
        let detail = if play_label.is_empty() {
            String::new()
        } else if remaining_minutes.is_some() {
            format!(
                "{} · {}",
                play_label,
                runtime_label(remaining_minutes.unwrap_or(0))
            )
        } else {
            play_label.clone()
        };
        (
            "Play".to_string(),
            detail,
            nuvio_ui::icons::Icon::Play,
            true,
        )
    } else {
        (
            "Play".to_string(),
            String::new(),
            nuvio_ui::icons::Icon::Play,
            true,
        )
    };

    let library_label = if in_library {
        if zone == DetailZone::Library && !state.library_just_added {
            "Remove from Library"
        } else {
            "In Library"
        }
    } else {
        "Add to Library"
    }
    .to_string();
    let library_icon = if in_library {
        nuvio_ui::icons::Icon::BookmarkFill
    } else {
        nuvio_ui::icons::Icon::Bookmark
    };
    let has_restart = resume.is_some() && play_enabled && !selected_not_out && !no_episodes;

    let show_source_area = !no_episodes;
    let (source_focusable, source_label, source_detail, source_count, source_alert) =
        if !show_source_area {
            (false, String::new(), String::new(), String::new(), false)
        } else if let Some(row) = rows.get(picked) {
            if play_error.is_some() {
                (
                    true,
                    "That source didn't start".to_string(),
                    "Try another".to_string(),
                    format!("{} sources", rows.len()),
                    true,
                )
            } else {
                (
                    true,
                    row.picture.clone(),
                    if play_picked.is_some() {
                        "Your pick".to_string()
                    } else {
                        row.detail.clone()
                    },
                    format!("{} sources", rows.len()),
                    false,
                )
            }
        } else if stream_loading {
            (
                false,
                "Finding sources".to_string(),
                String::new(),
                String::new(),
                false,
            )
        } else if let Some(problem) = problem {
            match problem {
                torbox_ui::StreamProblem::NoAddon => (
                    false,
                    "No stream addon set up".to_string(),
                    "Add one in Settings".to_string(),
                    String::new(),
                    false,
                ),
                torbox_ui::StreamProblem::Empty => (
                    false,
                    "Nothing to play yet".to_string(),
                    "New releases can take a few weeks".to_string(),
                    String::new(),
                    false,
                ),
                torbox_ui::StreamProblem::Unreachable => (
                    false,
                    "Couldn't look for sources".to_string(),
                    "Check the TV's connection".to_string(),
                    String::new(),
                    true,
                ),
                torbox_ui::StreamProblem::BadAnswer => (
                    false,
                    "Couldn't look for sources".to_string(),
                    "Try again in a minute".to_string(),
                    String::new(),
                    true,
                ),
            }
        } else {
            (
                false,
                "Nothing to play yet".to_string(),
                "New releases can take a few weeks".to_string(),
                String::new(),
                false,
            )
        };

    let inputs = DetailRowInputs {
        play_label,
        play_detail,
        play_icon,
        play_enabled,
        library_label,
        library_icon,
        library_enabled: true,
        has_restart,
        source_focusable,
        source_label,
        source_detail,
        source_count,
        source_alert,
    };
    draw_detail_row(p, state, bar_focus, zone, &inputs, &mut hits, now);

    // Open source list panel (both films and series).
    if sources_open && !rows.is_empty() && show_source_area {
        draw_detail_source_list(p, state, &rows, picked, state.detail_source, &mut hits);
    } else if sources_open && rows.is_empty() && show_source_area {
        // Closed itself when data was replaced.
    }

    // Optional note (if any) stays hidden on this page.
    let _ = (play_note, title_now);

    state.detail_hits = hits;
}

/// Centres of the title, facts and filter rows shared by Movies, Series and Library.
const BROWSE_TITLE_Y: f32 = 146.0;
const BROWSE_FACTS_Y: f32 = 198.0;
const BROWSE_FILTER_Y: f32 = 262.0;
/// Posters are clipped here, just under the filter pills.
const BROWSE_CLIP_Y: f32 = 294.0;
/// "Loading" is only worth saying once a list has taken this long.
const LOADING_TEXT_MS: u32 = 400;

/// Filter pills for a row of labels, on the shared filter line.
fn browse_chip_rects<'a>(labels: impl Iterator<Item = &'a str>) -> Vec<Rect> {
    let widths: Vec<f32> = labels
        .map(|label| text_width(label, 26, FACE_BOLD) + 44.0)
        .collect();
    crate::components::chip_rects(&widths, MARGIN, BROWSE_FILTER_Y)
}

pub const LIBRARY_FILTERS: [&str; 3] = ["All", "Movies", "Series"];

/// Library filter under the pointer.
pub fn library_chip_at(x: f32, y: f32) -> Option<usize> {
    browse_chip_rects(LIBRARY_FILTERS.into_iter())
        .iter()
        .position(|r| r.contains(x, y))
}

/// Movies/Series filter under the pointer.
pub fn catalog_chip_at(kind: &str, x: f32, y: f32) -> Option<usize> {
    let filters = crate::torbox_ui::catalog_filters(kind);
    browse_chip_rects(filters.iter().map(|(label, _)| *label))
        .iter()
        .position(|r| r.contains(x, y))
}

fn draw_browse_chips(p: Painter, labels: &[&str], chosen: usize, focus: Option<usize>) {
    let rects = browse_chip_rects(labels.iter().copied());
    for (i, (label, r)) in labels.iter().zip(rects).enumerate() {
        let look = if focus == Some(i) {
            crate::components::Look::Focused
        } else if i == chosen {
            crate::components::Look::Kept
        } else {
            crate::components::Look::Rest
        };
        crate::components::chip(p, r, label, look);
    }
}

/// Star and rating, year, length, two genres.
fn browse_facts(item: &MetaPreview) -> String {
    let mut facts = Vec::new();
    if let Some(rating) = item.imdb_rating.as_deref().filter(|s| !s.is_empty()) {
        facts.push(format!("\u{2605} {rating}"));
    }
    if let Some(year) = item
        .release_info
        .as_deref()
        .or(item.released.as_deref())
        .filter(|s| !s.is_empty())
    {
        facts.push(year.chars().take(4).collect());
    }
    if let Some(runtime) = item.runtime.as_deref().filter(|s| !s.is_empty()) {
        facts
            .push(parse_runtime_minutes(runtime).map_or_else(|| runtime.to_owned(), runtime_label));
    }
    if !item.genres.is_empty() {
        let genres: Vec<&str> = item.genres.iter().take(2).map(String::as_str).collect();
        facts.push(genres.join(", "));
    }
    facts.join("  \u{b7}  ")
}

/// The focused title's backdrop behind the heading, dissolving into the canvas at the posters.
fn draw_browse_picture(p: Painter, state: &mut State) {
    let alpha = state.sky_alpha.clamp(0.0, 1.0);
    let Some(id) = state.sky_shown.clone().filter(|_| alpha > 0.004) else {
        return;
    };
    let Some(tex) = state.art.touch_sky(&id) else {
        return;
    };
    p.tex_uv(
        tex,
        [0.0, 0.040, 1.0, 0.2722],
        Rect::new(0.0, 0.0, W, BROWSE_CLIP_Y),
        0.0,
        [0.88, 0.88, 0.88, alpha],
    );
    draw_line_shade(p, &id, 0.88, alpha);
    let ground = canvas_at(BROWSE_CLIP_Y);
    let stops = [
        (30.0, 0.0),
        (110.0, 0.24),
        (200.0, 0.60),
        (262.0, 0.90),
        (BROWSE_CLIP_Y, 1.0),
    ];
    for pair in stops.windows(2) {
        let ((y0, a0), (y1, a1)) = (pair[0], pair[1]);
        let (top, bot) = (
            with_alpha(ground, a0 * alpha),
            with_alpha(ground, a1 * alpha),
        );
        p.rect(Rect::new(0.0, y0, W, y1 - y0), 0.0, top, bot, 0.0);
    }
    let clear = with_alpha(ground, 0.0);
    p.grad4(
        Rect::new(0.0, 0.0, 1360.0, BROWSE_CLIP_Y),
        [
            with_alpha(ground, 0.30 * alpha),
            clear,
            clear,
            with_alpha(ground, 0.92 * alpha),
        ],
    );
}

fn draw_browse_heading(p: Painter, title: &str, facts: &str) {
    let title = ellipsis_to_fit(title, 50, FACE_BOLD, 1200.0);
    text_vcenter(p, &title, MARGIN, BROWSE_TITLE_Y, 50, CREAM, 0, FACE_BOLD);
    text_vcenter(p, facts, MARGIN, BROWSE_FACTS_Y, 28, SAND, 0, FACE_MED);
}

/// Note the focused poster, then draw its title and facts, fading up after a move.
fn draw_browse_title(p: Painter, state: &mut State, tag: u8, selected: usize, item: &MetaPreview) {
    let now = state.now_ms;
    if state.browse.focus(tag, selected, now) {
        state.focus_changed_ms = now;
        state.recover_sky(now);
    }
    let up = state.browse.part(now, BrowseLight::IN_MS);
    draw_browse_heading(
        p.alpha(crate::motion::lerp(0.3, 1.0, up)),
        &item.name,
        &browse_facts(item),
    );
}

/// A flat place-holder where a poster will be (or never will).
fn draw_poster_tile(p: Painter, r: Rect, focused: bool) {
    let fill = [1.0, 0.94, 0.86, if focused { 0.10 } else { 0.07 }];
    p.rect(r, crate::components::POSTER_RADIUS, fill, fill, 0.0);
}

fn draw_poster_cell(p: Painter, state: &mut State, item: &MetaPreview, r: Rect, light: f32) {
    let radius = crate::components::POSTER_RADIUS;
    if let Some(tex) = state.art.touch_plate(&item.id) {
        let light = if light < 1.0 && !p.tex_rest(tex, r, radius) {
            1.0
        } else {
            light
        };
        if light > 0.004 {
            p.tex(tex, r, radius, [1.0, 1.0, 1.0, light]);
        }
        return;
    }
    let focused = light > 0.5;
    draw_poster_tile(p, r, focused);
    if poster_url(item).is_none() || lock_art().failed_plates.contains(&item.id) {
        let lines = wrap_lines(&item.name, 28, FACE_BOLD, r.w - 36.0, 5);
        for (i, line) in lines.iter().enumerate() {
            let cy = r.y + 36.0 + i as f32 * 34.0;
            text_vcenter(p, line, r.x + 18.0, cy, 28, SAND, 0, FACE_BOLD);
        }
    }
}

/// The poster grid of Movies, Series and Library: two full rows, the top of a third, and a focus
/// ring that stays still while the rows move under it. `tag` tells the pages' scrolls apart.
fn draw_poster_grid(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    items: &[MetaPreview],
    (tag, selected, fire_here): (u8, usize, bool),
) {
    let grid = crate::components::Grid::BROWSE;
    let start_row = grid.start_row(selected, items.len());
    state.sync_grid_scroll(tag, start_row, grid.row_pitch, state.now_ms);
    let offset = state.grid_scroll.pos;
    let moving = offset != 0.0 || state.grid_scroll.vel != 0.0;
    // Rows still leaving sit above the window when it moved down, below it when it moved up.
    let first_row = if offset > 0.0 {
        start_row.saturating_sub(1)
    } else {
        start_row
    };
    let first = first_row * grid.cols;
    let count = grid.cols * if moving { 4 } else { 3 };
    let mut missing: Vec<MetaPreview> = items
        .iter()
        .skip(first)
        .take(count)
        .filter(|item| !state.art.has_plate(&item.id))
        .cloned()
        .collect();
    if let Some(pos) = missing.iter().position(|m| m.id == items[selected].id) {
        missing[..=pos].rotate_right(1);
    }
    if !missing.is_empty() {
        queue_posters_focus(shared.clone(), missing);
    }
    p.clip(Rect::new(0.0, BROWSE_CLIP_Y, W, H - BROWSE_CLIP_Y));
    let cells = p.alpha(state.browse.list_alpha(state.now_ms));
    for (idx, item) in items.iter().enumerate().skip(first).take(count) {
        let r = grid.rect(idx, start_row, offset);
        let light = state.browse.light(idx, selected, state.now_ms);
        draw_poster_cell(cells, state, item, r, light);
        if item.kind != "series" && tag == 2 {
            draw_poster_progress(p, r, &item.id);
        }
    }
    let ring = grid.rect(selected, start_row, 0.0);
    let opening = state.browse.part(state.now_ms, BrowseLight::RING_MS);
    let out = crate::motion::lerp(3.0, crate::components::RING_OUT, opening);
    crate::components::poster_ring(p, ring, fire_here, out);
    p.clip_clear();
}

/// Part-watched films only: a 6 px bar near the bottom of the poster.
fn draw_poster_progress(p: Painter, r: Rect, id: &str) {
    let Some(frac) = crate::history::film_progress(id) else {
        return;
    };
    let bar = Rect::new(r.x + 16.0, r.y + r.h - 21.0, r.w - 32.0, 6.0);
    let track = with_alpha(CREAM, 0.30);
    p.rect(bar, 3.0, track, track, 0.0);
    let done = Rect::new(bar.x, bar.y, (bar.w * frac).max(6.0), 6.0);
    p.rect(done, 3.0, CREAM, CREAM, 0.0);
}

/// Movies and Series: the focused title and its facts, the filters, and the poster grid.
pub fn draw_catalog(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    focus: Option<u32>,
    kind: &str,
) {
    state.upload_pending();
    let (loading, failed, items, filter) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.catalog.loading,
            model.catalog.error.is_some(),
            model.catalog.items.clone(),
            model.catalog.filter.clone(),
        )
    };
    draw_browse_picture(p, state);
    let page = usize::from(kind == "series");
    let filters = crate::torbox_ui::catalog_filters(kind);
    let chosen = filters.iter().position(|(_, k)| *k == filter).unwrap_or(0);
    let labels: Vec<&str> = filters.iter().map(|(label, _)| *label).collect();
    let nouns = ["movies", "series"][page];
    if !loading && state.catalog_loading_since.take().is_some() {
        state.browse.list_ms = Some(state.now_ms);
    }
    if items.is_empty() {
        if loading {
            let now = state.now_ms;
            let since = *state.catalog_loading_since.get_or_insert(now);
            let slow = now.wrapping_sub(since) >= LOADING_TEXT_MS;
            let line = if slow {
                format!("Loading {nouns}")
            } else {
                String::new()
            };
            draw_browse_heading(p, labels[chosen], &line);
            draw_loading_tiles(p, focus.is_some() && state.catalog_filter_focus.is_none());
        } else {
            // There is no poster to stand on, so the remote waits on the filters.
            if state.bar_focus.is_none() && state.catalog_filter_focus.is_none() {
                state.catalog_filter_focus = Some(chosen);
            }
            if failed {
                let help = "Check the TV's connection, then press OK to try again.";
                draw_browse_heading(p, &format!("Couldn't load {nouns}"), help);
            } else {
                draw_browse_heading(p, "Nothing here right now", "Choose another filter.");
            }
        }
        draw_browse_chips(p, &labels, chosen, state.catalog_filter_focus);
        return;
    }
    let selected = focus
        .map_or(state.catalog_focus[page], |value| value as usize)
        .min(items.len() - 1);
    state.catalog_focus[page] = selected;
    draw_browse_title(p, state, page as u8, selected, &items[selected]);
    draw_browse_chips(p, &labels, chosen, state.catalog_filter_focus);
    if selected + 3 * 7 >= items.len() && items.len() < 200 {
        crate::torbox_ui::load_more_catalog(shared);
    }
    let fire_here = focus.is_some() && state.catalog_filter_focus.is_none();
    draw_poster_grid(p, shared, state, &items, (page as u8, selected, fire_here));
}

fn draw_loading_tiles(p: Painter, fire_here: bool) {
    let grid = crate::components::Grid::BROWSE;
    for i in 0..grid.cols * 3 {
        draw_poster_tile(p, grid.rect(i, 0, 0.0), i == 0);
    }
    let first = grid.rect(0, 0, 0.0);
    crate::components::poster_ring(p, first, fire_here, crate::components::RING_OUT);
}

fn draw_settings_section_column(
    p: Painter,
    sections: &[(&'static str, Vec<(usize, String)>)],
    section: usize,
    on_sections: bool,
) {
    let col = Rect::new(MARGIN, BODY_Y, 320.0, 640.0);
    glass(p, col, 28.0, false, None);
    p.rring(col, 28.0, 1.4, with_alpha(CREAM, 0.14));
    for (i, (name, _)) in sections.iter().enumerate() {
        let r = Rect::new(MARGIN + 12.0, BODY_Y + 24.0 + i as f32 * 68.0, 296.0, 56.0);
        let active = i == section;
        let focused = on_sections && active;
        if focused {
            p.rect(r, 18.0, fire(), fire(), 0.0);
        } else if active {
            p.rect(
                r,
                18.0,
                [1.0, 0.94, 0.86, 0.16],
                [1.0, 0.94, 0.86, 0.11],
                0.0,
            );
        }
        text_vcenter(
            p,
            name,
            r.x + 22.0,
            r.y + 28.0,
            26,
            if focused {
                INK
            } else if active {
                CREAM
            } else {
                SAND
            },
            0,
            FACE_BOLD,
        );
    }
}

fn draw_settings_account_card(p: Painter, pane_x: f32, pane_w: f32, account: &SettingsAccount) {
    let card = Rect::new(pane_x, BODY_Y, pane_w, 104.0);
    glass(p, card, 24.0, false, None);
    p.rring(card, 24.0, 1.3, with_alpha(CREAM, 0.14));
    let addon = if account.addon_configured {
        "configured"
    } else {
        "not configured"
    };
    let (line1, line2) = match &account.status {
        torbox_ui::Status::SignedIn => (
            format!(
                "TorBox connected{}",
                account
                    .email
                    .as_deref()
                    .map(|v| format!(" \u{b7} {v}"))
                    .unwrap_or_default()
            ),
            format!(
                "{} plan  \u{b7}  {} items cached  \u{b7}  Stream addon {addon}",
                account.plan, account.count
            ),
        ),
        torbox_ui::Status::SignedOut => (
            "TorBox not connected".to_string(),
            format!("Stream addon {addon}"),
        ),
        torbox_ui::Status::Starting | torbox_ui::Status::Checking => (
            "Checking TorBox account\u{2026}".to_string(),
            format!("Stream addon {addon}"),
        ),
        torbox_ui::Status::Awaiting { .. } => (
            "Waiting for TorBox sign-in\u{2026}".to_string(),
            "Enter the code shown on the TorBox page.".to_string(),
        ),
    };
    let l1 = ellipsis_to_fit(&line1, 28, FACE_BOLD, pane_w - 2.0 * PAD);
    let l2 = ellipsis_to_fit(&line2, 22, FACE_MED, pane_w - 2.0 * PAD);
    text_vcenter(p, &l1, pane_x + PAD, BODY_Y + 38.0, 28, CREAM, 0, FACE_BOLD);
    text_vcenter(p, &l2, pane_x + PAD, BODY_Y + 74.0, 22, SAND, 0, FACE_MED);
}

struct SettingsAccount {
    status: torbox_ui::Status,
    email: Option<String>,
    plan: String,
    count: usize,
    addon_configured: bool,
}

fn draw_settings_rows(
    p: Painter,
    rows: &[(usize, String)],
    pane_x: f32,
    pane_w: f32,
    start_y: f32,
    focus_row: Option<usize>,
) {
    for (slot, (_, label)) in rows.iter().enumerate() {
        let y = start_y + slot as f32 * 82.0;
        let r = Rect::new(pane_x, y, pane_w, 72.0);
        let look = if focus_row == Some(slot) {
            crate::components::Look::Focused
        } else {
            crate::components::Look::Rest
        };
        let row = crate::components::SettingRow {
            name: label,
            value: "",
        };
        row.draw(p, r, look);
    }
}

/// Lamplight Settings: sections on the left, the active section's settings on the right.
pub fn draw_settings(p: Painter, shared: &Shared, state: &mut State) {
    let (status, email, plan, count, sections) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.status.clone(),
            model.user.as_ref().and_then(|user| user.email.clone()),
            torbox_ui::plan_name(model.user.as_ref().and_then(|user| user.plan)).to_string(),
            model.library.len(),
            torbox_ui::settings_sections(&model),
        )
    };
    let account = SettingsAccount {
        status,
        email,
        plan,
        count,
        addon_configured: torbox_ui::stream_addon_base().is_some(),
    };
    let section = state.settings_section.min(sections.len().saturating_sub(1));
    let pane_x = 480.0;
    let pane_w = CONTENT_RIGHT - pane_x;
    draw_settings_section_column(p, &sections, section, state.settings_on_sections);
    text_vcenter(
        p,
        sections[section].0,
        pane_x,
        TITLE_Y,
        50,
        CREAM,
        0,
        FACE_BOLD,
    );
    if section == 4 {
        let lines = [
            "Nuvio 0.10.0  \u{b7}  native webOS build",
            "Stream data by IntroDB and AniSkip (ODbL)",
            "Metadata and artwork by Cinemeta and Metahub",
        ];
        for (i, line) in lines.iter().enumerate() {
            text_vcenter(
                p,
                line,
                pane_x,
                BODY_Y + 40.0 + i as f32 * 52.0,
                26,
                SAND,
                0,
                FACE_MED,
            );
        }
        return;
    }
    let mut start_y = BODY_Y;
    if section == 3 {
        draw_settings_account_card(p, pane_x, pane_w, &account);
        start_y += 128.0;
    }
    let focus_row = if state.settings_on_sections {
        None
    } else {
        Some(state.settings_row)
    };
    draw_settings_rows(p, &sections[section].1, pane_x, pane_w, start_y, focus_row);
}

/// Library: saved shows and movies on the same page as Movies and Series.
pub fn draw_library(p: Painter, shared: &Shared, state: &mut State, focus: Option<u32>) {
    state.upload_pending();
    let (saved, filter) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let saved: Vec<MetaPreview> = crate::torbox_ui::library_filtered_indices(&model)
            .iter()
            .filter_map(|&i| model.saved.get(i).map(|entry| entry.to_preview()))
            .collect();
        (saved, model.library_filter)
    };
    draw_browse_picture(p, state);
    let chosen = filter as usize;
    let chip_focus = state.library_filter_focus.then_some(chosen);
    draw_browse_chips(p, &LIBRARY_FILTERS, chosen, chip_focus);
    if saved.is_empty() {
        draw_browse_heading(p, "Library", "");
        text_vcenter(
            p,
            if filter == 0 {
                "Nothing saved yet"
            } else if filter == 1 {
                "No saved movies"
            } else {
                "No saved series"
            },
            MARGIN,
            380.0,
            34,
            CREAM,
            0,
            FACE_BOLD,
        );
        text_vcenter(
            p,
            "Open a show or movie and choose Add to Library.",
            MARGIN,
            434.0,
            26,
            SAND,
            0,
            FACE_MED,
        );
        let btn = Rect::new(MARGIN, 488.0, 276.0, 68.0);
        let focused = focus.is_some();
        if focused {
            p.rect(btn, 34.0, fire(), fire(), 0.0);
        } else {
            p.rect(btn, 34.0, detail_wash(0.14), detail_wash(0.14), 0.0);
        }
        text_vcenter(
            p,
            "Browse movies",
            btn.x + btn.w * 0.5,
            btn.y + 34.0,
            28,
            if focused { INK } else { CREAM },
            1,
            FACE_BOLD,
        );
        return;
    }
    let count = format!(
        "{} title{}, newest first",
        saved.len(),
        if saved.len() == 1 { "" } else { "s" }
    );
    text_vcenter(
        p,
        &count,
        CONTENT_RIGHT,
        BROWSE_FILTER_Y,
        26,
        SAND,
        2,
        FACE_MED,
    );
    let selected = focus
        .map_or(state.library_focus, |value| value as usize)
        .min(saved.len() - 1);
    state.library_focus = selected;
    draw_browse_title(p, state, 2, selected, &saved[selected]);
    let fire_here = focus.is_some() && !state.library_filter_focus;
    draw_poster_grid(p, shared, state, &saved, (2, selected, fire_here));
}

fn action_row(p: Painter, r: Rect, label: &str, focused: bool) {
    if focused {
        p.rect(r, 24.0, fire(), fire(), 0.0);
        p.rring(r, 24.0, 1.6, with_alpha(CREAM, 0.28));
    } else {
        p.rect_rimmed_w(
            r,
            24.0,
            [1.0, 0.94, 0.86, 0.08],
            [1.0, 0.94, 0.86, 0.05],
            with_alpha(CREAM, 0.14),
            1.2,
            1.2,
        );
    }
    text_vcenter(
        p,
        label,
        r.x + PAD,
        r.y + r.h * 0.5,
        29,
        if focused { INK } else { CREAM },
        0,
        FACE_BOLD,
    );
}

/// Lamplight TorBox page: account status, device sign-in code and action rows on the shared
/// layout grid (left margin 96, full content width, rows matching Settings).
#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
pub fn draw_torbox(p: Painter, shared: &Shared, focus: Option<u32>) {
    let (status, email, plan, note, error, count, labels) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.status.clone(),
            model.user.as_ref().and_then(|u| u.email.clone()),
            torbox_ui::plan_name(model.user.as_ref().and_then(|u| u.plan)),
            model.note.clone(),
            model.error.clone(),
            model.library.len(),
            torbox_ui::action_labels(&model),
        )
    };
    text_vcenter(p, "TorBox", MARGIN, TITLE_Y, 54, CREAM, 0, FACE_BOLD);
    text_vcenter(
        p,
        "Account and downloads behind playback.",
        MARGIN,
        SUBTITLE_Y,
        26,
        SAND,
        0,
        FACE_MED,
    );

    // Glass card holding the account state / sign-in code.
    let card = Rect::new(MARGIN, BODY_Y, CONTENT_W, 360.0);
    glass(p, card, 28.0, true, None);
    p.rring(card, 28.0, 1.4, with_alpha(CREAM, 0.18));
    let x = MARGIN + PAD;
    let text_w = CONTENT_W - 2.0 * PAD;
    let mut y = BODY_Y + 46.0;
    let error_color = [1.0, 0.56, 0.48, 1.0];
    let draw_error = |p: Painter, y: &mut f32| {
        if let Some(error) = error.as_deref() {
            for line in wrap_lines(error, 26, FACE_MED, text_w, 2) {
                text_vcenter(p, &line, x, *y, 26, error_color, 0, FACE_MED);
                *y += 34.0;
            }
        }
    };
    match &status {
        torbox_ui::Status::SignedOut => {
            text_vcenter(
                p,
                "Sign in to your TorBox account to see your cloud library.",
                x,
                y,
                32,
                CREAM,
                0,
                FACE_BOLD,
            );
            y += 48.0;
            text_vcenter(
                p,
                "You will get a short code to enter on torbox.app.",
                x,
                y,
                26,
                SAND,
                0,
                FACE_MED,
            );
            y += 44.0;
            draw_error(p, &mut y);
        }
        torbox_ui::Status::Starting => {
            text_vcenter(p, "Starting TorBox sign-in…", x, y, 32, CREAM, 0, FACE_BOLD);
            y += 48.0;
            draw_error(p, &mut y);
        }
        torbox_ui::Status::Checking => {
            text_vcenter(
                p,
                "Checking your saved TorBox account…",
                x,
                y,
                32,
                CREAM,
                0,
                FACE_BOLD,
            );
            y += 48.0;
            draw_error(p, &mut y);
        }
        torbox_ui::Status::Awaiting { start } => {
            text_vcenter(
                p,
                "Open this page on your phone or computer:",
                x,
                y,
                26,
                SAND,
                0,
                FACE_MED,
            );
            y += 40.0;
            let url = if start.verification_url.is_empty() {
                &start.friendly_verification_url
            } else {
                &start.verification_url
            };
            let url = ellipsis_to_fit(url, 34, FACE_BOLD, text_w);
            text_vcenter(p, &url, x, y, 34, CREAM, 0, FACE_BOLD);
            y += 46.0;
            text_vcenter(
                p,
                "Enter this code on torbox.app:",
                x,
                y,
                26,
                SAND,
                0,
                FACE_MED,
            );
            y += 62.0;
            text_vcenter(p, &start.user_code, x, y, 84, fire(), 0, FACE_BOLD);
            y += 66.0;
            let waiting = note
                .clone()
                .unwrap_or_else(|| "Waiting for authorization…".into());
            let waiting = ellipsis_to_fit(&waiting, 24, FACE_MED, text_w);
            text_vcenter(p, &waiting, x, y, 24, SAND, 0, FACE_MED);
        }
        torbox_ui::Status::SignedIn => {
            let who = email.as_deref().unwrap_or("TorBox account");
            text_vcenter(p, who, x, y, 36, CREAM, 0, FACE_BOLD);
            y += 48.0;
            text_vcenter(
                p,
                &format!("{plan} plan  ·  {count} items in TorBox cloud"),
                x,
                y,
                28,
                SAND,
                0,
                FACE_MED,
            );
            y += 42.0;
            text_vcenter(
                p,
                "Downloads are under Settings, TorBox downloads.",
                x,
                y,
                26,
                SAND,
                0,
                FACE_MED,
            );
            y += 40.0;
            if let Some(note) = note.as_deref() {
                let line = ellipsis_to_fit(note, 24, FACE_MED, text_w);
                text_vcenter(p, &line, x, y, 24, SAND, 0, FACE_MED);
                y += 34.0;
            }
            draw_error(p, &mut y);
        }
    }

    // Action rows on the same frame as Settings.
    let mut row_y = BODY_Y + 360.0 + 36.0;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::new(MARGIN, row_y, 720.0, 76.0);
        action_row(p, r, label, focus == Some(i as u32));
        row_y += 88.0;
    }
}

/// Lamplight TorBox downloads page, opened from Settings → TorBox downloads.
/// Human label for a TorBox download: kind, size, state, file count — never the raw filename.
fn download_label(item: &nuvio_data::DownloadItem) -> String {
    let kind = match item.download_type.to_ascii_lowercase().as_str() {
        "torrent" | "torrents" => "Torrent",
        "usenet" => "Usenet",
        "webdl" | "web_download" | "webdownload" => "Web download",
        _ => "Download",
    };
    let mut parts: Vec<String> = vec![kind.to_string()];
    if let Some(size) = item.size.filter(|s| *s > 0) {
        parts.push(torbox_ui::human_bytes(size));
    }
    if let Some(state) = item
        .download_state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parts.push(state.to_ascii_lowercase());
    }
    if item.files.len() > 1 {
        parts.push(format!("{} files", item.files.len()));
    }
    parts.join(" · ")
}

pub fn draw_torbox_downloads(p: Painter, shared: &Shared, focus: Option<u32>) {
    let (status, loading, error, items) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.status.clone(),
            model.library_view.loading,
            model.library_view.error.clone(),
            model.library.clone(),
        )
    };
    text_vcenter(
        p,
        "TorBox downloads",
        MARGIN,
        TITLE_Y,
        54,
        CREAM,
        0,
        FACE_BOLD,
    );
    if status != torbox_ui::Status::SignedIn {
        text_vcenter(
            p,
            "Sign in to TorBox under Settings to see your cloud downloads.",
            MARGIN,
            SUBTITLE_Y,
            26,
            SAND,
            0,
            FACE_MED,
        );
        return;
    }
    if loading && items.is_empty() {
        text_vcenter(
            p,
            "Loading your TorBox library…",
            MARGIN,
            SUBTITLE_Y,
            26,
            SAND,
            0,
            FACE_MED,
        );
        return;
    }
    if let Some(err) = error {
        let line = ellipsis_to_fit(&err, 26, FACE_MED, CONTENT_W);
        text_vcenter(p, &line, MARGIN, SUBTITLE_Y, 26, SAND, 0, FACE_MED);
    } else {
        let count_line = format!("{} downloads in TorBox cloud", items.len());
        text_vcenter(p, &count_line, MARGIN, SUBTITLE_Y, 26, SAND, 0, FACE_MED);
    }
    if items.is_empty() {
        text_vcenter(p, "No downloads yet.", MARGIN, 360.0, 32, SAND, 0, FACE_MED);
        return;
    }
    let selected = (focus.unwrap_or(0) as usize).min(items.len().saturating_sub(1));
    let start = selected.saturating_sub(6);
    for (slot, item) in items.iter().skip(start).take(7).enumerate() {
        let idx = start + slot;
        let r = Rect::new(MARGIN, BODY_Y + slot as f32 * 92.0, CONTENT_W, 80.0);
        action_row(p, r, "", focus == Some(idx as u32));
        let name = ellipsis_to_fit(&download_label(item), 29, FACE_BOLD, CONTENT_W - 2.0 * PAD);
        text_vcenter(
            p,
            &name,
            r.x + PAD,
            r.y + 40.0,
            29,
            if focus == Some(idx as u32) {
                INK
            } else {
                CREAM
            },
            0,
            FACE_BOLD,
        );
    }
}

fn focused_id(shared: &Shared, state: &State) -> String {
    let model = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    row_items(&model, state.row)
        .get(state.row_focus[state.row.min(5)])
        .map(|item| item.id.clone())
        .unwrap_or_default()
}

/// Static canvas glow, then the focused title's picture full-bleed under the bar. The picture
/// ends in a clean smooth fade into the dark ground (no dithered/noise overlay on the art).
fn draw_backdrop(p: Painter, state: &mut State, now: u32, _view: &Option<FocusView>) {
    let _ = now;
    paint_canvas(p);
    let Some(id) = state.sky_shown.clone() else {
        return;
    };
    let Some(tex) = state.art.touch_sky(&id) else {
        return;
    };
    let alpha = state.sky_alpha.clamp(0.0, 1.0);
    if alpha <= 0.004 {
        return;
    }
    // Hero picture: full bleed from the very top behind the glass bar down to y 624 (cropped from
    // the source top; 1920x624 of a 16:9 image is v 0..0.578, aspect preserved), dissolving into
    // the valley ground through blue noise over its last 100px. No seam under the bar.
    p.tex_uv(
        tex,
        [0.0, 0.040, 1.0, 0.5778],
        Rect::new(0.0, 0.0, W, 624.0),
        0.0,
        [0.78, 0.74, 0.80, alpha],
    );
    draw_line_shade(p, &id, 0.76, alpha);
    // Clean smooth fade of the last stretch into the canvas (no noisy dither band).
    let bottom = [0.020, 0.011, 0.024];
    p.rect(
        Rect::new(0.0, 490.0, W, 134.0),
        0.0,
        [bottom[0], bottom[1], bottom[2], 0.0],
        [bottom[0], bottom[1], bottom[2], 1.0],
        0.0,
    );
    p.rect(
        Rect::new(0.0, 624.0, W, H - 624.0),
        0.0,
        [bottom[0], bottom[1], bottom[2], 1.0],
        [bottom[0], bottom[1], bottom[2], 1.0],
        0.0,
    );
}

#[cfg(test)]
mod line_tests {
    use super::*;

    #[test]
    fn clock_is_the_same_width_for_any_four_digits() {
        for text in ["10:08", "11:11"] {
            let cells = clock_cells(text, CONTENT_RIGHT);
            assert_eq!(cells[0].1, CONTENT_RIGHT - 82.0 + 9.0);
            assert_eq!(cells[4].1, CONTENT_RIGHT - 9.0);
        }
    }

    #[test]
    fn shade_darkens_only_bright_pictures() {
        assert_eq!(line_shade_alpha(0.2), 0.0);
        assert!((line_shade_alpha(0.88) - 0.670).abs() < 0.001);
        assert_eq!(sky_peak(&vec![255u8; SKY_W * 720 * 3]), 1.0);
        assert_eq!(sky_peak(&vec![0u8; SKY_W * 720 * 3]), 0.0);
    }

    #[test]
    fn line_opens_folds_and_comes_to_rest() {
        let layout = [(74.0, 120.0), (198.0, 136.0), (338.0, 124.0)];
        let mut line = NavLine::default();
        let mut now = 0;
        let mut settle = |line: &mut NavLine, active, focused| {
            for _ in 0..90 {
                now += 16;
                line.step(&layout, active, focused, false, now);
            }
            assert!(!line.moving());
        };
        settle(&mut line, 1, None);
        assert_eq!((line.open, line.name.pos), (0.0, LINE_X));
        settle(&mut line, 1, Some(1));
        assert_eq!((line.open, line.warm, line.name.pos), (1.0, 1.0, 220.0));
        settle(&mut line, 1, Some(2));
        assert_eq!(line.pill.pos, 400.0);
        // Opening Series: its word goes to the margin and the others leave.
        settle(&mut line, 2, None);
        assert_eq!((line.open, line.warm, line.name.pos), (0.0, 0.0, LINE_X));
    }

    #[test]
    fn a_held_key_lights_only_the_newest_poster() {
        let mut light = BrowseLight::default();
        light.focus(0, 0, 1000);
        light.focus(0, 1, 2000);
        assert_eq!(light.from, Some(0));
        light.focus(0, 2, 2050);
        assert_eq!(light.from, None);
        assert_eq!(light.light(2, 2, 2050), 1.0);
        assert!(!light.focus(0, 2, 2060));
    }
}

#[cfg(test)]
mod splash_tests {
    use super::*;

    #[test]
    fn cover_resize_outputs_opaque_rgb() {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
        let out = cover_resize(&img, 3, 2);
        assert_eq!(out.len(), 3 * 2 * 3);
        assert_eq!(&out[..3], &[10, 20, 30]);
    }

    #[test]
    fn lamp_follows_the_splash_timeline() {
        let (x, y, w, h) = splash_lamp_at(0.0);
        assert!((x - 563.0).abs() < 0.01 && (y - 636.0).abs() < 0.01);
        assert!((w - 100.0).abs() < 0.01 && (h - 100.0).abs() < 0.01);
        let (x, y, w, h) = splash_lamp_at(200.0);
        assert!((x - 563.0).abs() < 0.01 && (y + h / 2.0 - 686.0).abs() < 0.01);
        assert!(w > 100.0 && h < 100.0);
        let (x, y, w, h) = splash_lamp_at(680.0);
        assert!((x - 1202.0).abs() < 0.01 && (y - 392.0).abs() < 0.01);
        assert!((w - 100.0).abs() < 0.01 && (h - 100.0).abs() < 0.01);
        let rest = splash_lamp_at(1300.0);
        assert!((rest.0 - 1202.0).abs() < 0.01 && (rest.1 - 392.0).abs() < 0.01);
    }

    #[test]
    fn exit_starts_on_the_plain_picture() {
        let left = 1.0 - crate::motion::in_out_cubic(0.0);
        assert_eq!(left, 1.0);
        assert_eq!(splash_span(0.0, 0.0, 300.0), 0.0);
    }

    #[test]
    fn skip_uses_tick_clock_not_key_clock() {
        let mut state = State {
            now_ms: 500,
            splash_start: Some(400),
            ..State::default()
        };
        state.skip_splash(9999);
        assert_eq!(state.splash_release, Some(500));
    }
}

#[cfg(all(test, feature = "wayland"))]
mod audio_stats_tests {
    use super::*;

    #[test]
    fn tv_confirmed_atmos_settles_the_source_claim() {
        assert_eq!(
            atmos_claim("Atmos", Some("eac3"), true),
            AtmosClaim::Confirmed
        );
        assert_eq!(
            atmos_claim("atmos", Some("truehd"), true),
            AtmosClaim::Confirmed
        );
        assert_eq!(
            atmos_claim("Atmos", Some("eac3"), false),
            AtmosClaim::Unconfirmed
        );
        assert_eq!(atmos_claim("Atmos", Some("dts"), true), AtmosClaim::Wrong);
    }

    #[test]
    fn sound_summary_shows_confirmed_atmos_without_bogus_mono() {
        assert_eq!(sound_summary(Some("eac3"), Some(1), true), "DD+ Atmos");
        assert_eq!(sound_summary(Some("eac3"), Some(6), true), "DD+ 5.1 Atmos");
        assert_eq!(
            sound_summary(Some("truehd"), Some(8), true),
            "TrueHD 7.1 Atmos"
        );
    }
}
