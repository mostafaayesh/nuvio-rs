//! Lamplight: the Nuvio UI v3 visual kit and Home screen.
//!
//! One valley printed in six inks with blue noise; one glass for every surface that carries text or
//! controls; one card that opens from a poster; one lamp (Fire) marking where the arrows are.
//! See `docs/REDESIGN-V3.md`. Fixed palette for now: Dusk; Night/Morning follow later.

use crate::torbox_ui::{self, Shared, TorBoxModel};
use nuvio_data::{Meta, MetaPreview};
use nuvio_ui::{Painter, Rect};
use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_uint};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;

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
fn fire() -> [f32; 4] {
    FIRE_DEFAULT
}

fn tint() -> [f32; 4] {
    ACCENT.with(|accent| accent.get())
}

#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn current_tint() -> [f32; 4] {
    tint()
}

/// Publish the selected title's extracted colour directly (no warm bias): panels, button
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
// Blue noise / valley / artwork grades (workers and init)
// ---------------------------------------------------------------------------------------------

/// Small deterministic periodic noise used by the hero dissolve band (64x64 tile).
fn noise_at(x: usize, y: usize) -> f32 {
    let gx = (x & 63) as f32;
    let gy = (y & 63) as f32;
    let v = 52.982_914 * (0.067_110_56 * gx + 0.005_837_15 * gy).fract();
    v.fract().clamp(0.0, 1.0)
}

fn ink(i: usize) -> [f32; 4] {
    let c = DUSK[i];
    [c[0], c[1], c[2], 1.0]
}

// ---------------------------------------------------------------------------------------------
// Artwork store (workers)
// ---------------------------------------------------------------------------------------------

struct PlateArt {
    full: Vec<u8>,
    rest: Vec<u8>,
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

fn sky_ready(id: &str) -> bool {
    let store = lock_art();
    store.skies.contains_key(id) || store.uploaded_skies.contains(id)
}

fn poster_url(item: &MetaPreview) -> Option<String> {
    let url = item.poster.as_deref()?;
    if url.is_empty() {
        return None;
    }
    Some(
        url.replace("/poster/small/", "/poster/large/")
            .replace("/poster/medium/", "/poster/large/"),
    )
}

fn background_url(item: &MetaPreview) -> String {
    match item.background.as_deref().filter(|u| !u.is_empty()) {
        Some(url) => url
            .replace("/background/small/", "/background/large/")
            .replace("/background/medium/", "/background/large/"),
        None => format!(
            "https://images.metahub.space/background/large/{}/img",
            item.id
        ),
    }
}

/// Queue posters for the given Home items on a single worker (progressive, one at a time).
/// Pending ids are claimed synchronously so repeated calls (e.g. a redraw) never spawn duplicate
/// workers.
pub fn queue_posters(shared: Shared, items: Vec<MetaPreview>) {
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
    thread::spawn(move || {
        for (id, url) in jobs {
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
            torbox_ui::notify_changed(&shared);
        }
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
    thread::spawn(move || {
        let result = fetch_bytes(&url).and_then(|bytes| build_sky(&bytes));
        {
            let mut store = lock_art();
            store.pending_skies.remove(&id);
            match result {
                Some((sky, accent)) => {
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
        queue_posters(shared.clone(), items);
    }
}

fn row_items(model: &TorBoxModel, row: usize) -> &[MetaPreview] {
    match row {
        0 => &model.home.items,
        1 if !model.home.series.is_empty() => &model.home.series,
        1 => &model.history_items,
        _ => &model.history_items,
    }
}

fn home_rows(model: &TorBoxModel) -> usize {
    1 + usize::from(!model.home.series.is_empty()) + usize::from(!model.history_items.is_empty())
}

fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    if let Some(bytes) = crate::cache::get_fresh(url) {
        return Some(bytes);
    }
    let fetched = if !nuvio_net::net::global_init() || !nuvio_net::net::available() {
        None
    } else {
        nuvio_net::net::https_get_public_bounded(url, 6 * 1024 * 1024)
            .ok()
            .filter(|resp| resp.ok())
            .map(|resp| resp.body)
    };
    match fetched {
        Some(bytes) => {
            crate::cache::put(url, &bytes);
            Some(bytes)
        }
        None => crate::cache::get_stale(url),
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
    let mut out = Vec::with_capacity((tw * th * 4) as usize);
    for y in 0..th {
        let start = ((oy + y) * nw + ox) as usize * 4;
        out.extend_from_slice(&raw[start..start + tw as usize * 4]);
    }
    out
}

const PLATE_W_IMG: usize = 240;
const PLATE_H_IMG: usize = 360;
const SKY_W: usize = 960;
const SKY_H: usize = 540;

/// Resting grade: out of the lamplight but still a real poster (REDESIGN-V3 section 3).
fn grade_rest(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let r = px[0] as f32;
        let g = px[1] as f32;
        let b = px[2] as f32;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        px[0] = ((luma + 0.70 * (r - luma)) * 0.68 + 5.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        px[1] = ((luma + 0.70 * (g - luma)) * 0.735 + 9.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        px[2] = ((luma + 0.70 * (b - luma)) * 0.80 + 14.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }
}

/// Dominant vivid colour of an RGBA image as a bright, readable interface accent: hue histogram
/// weighted by saturation and brightness, then normalised to a fixed HSV (vivid, value 1) so the
/// dark ink stays legible on it.
fn extract_accent(rgba: &[u8], w: usize, h: usize) -> Option<[f32; 4]> {
    let total = w * h;
    if total == 0 || rgba.len() < total * 4 {
        return None;
    }
    let stride = (total / 6000).max(1);
    let mut bins = [[0f32; 3]; 12];
    let mut weights = [0f32; 12];
    for idx in (0..total).step_by(stride) {
        let p = &rgba[idx * 4..idx * 4 + 3];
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
pub fn prepare_accent(shared: &Shared, page: torbox_ui::Page, focus: Option<u32>, state: &State) {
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
        torbox_ui::Page::Movies | torbox_ui::Page::Series => {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let index = focus.unwrap_or(0) as usize;
            model
                .catalog
                .items
                .get(index)
                .and_then(|item| accent_of(&item.id))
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
    let mut rest = full.clone();
    grade_rest(&mut rest);
    Some((PlateArt { full, rest }, accent))
}

fn build_sky(bytes: &[u8]) -> Option<(Vec<u8>, Option<[f32; 4]>)> {
    let img = decode_rgba(bytes)?;
    let mut out = cover_resize(&img, SKY_W as u32, SKY_H as u32);
    let accent = extract_accent(&out, SKY_W, SKY_H);
    // Lamplight grade: keep the title's own colour, cool the shadows a touch and dim it so
    // cream interface type never fights the picture.
    for px in out.as_chunks_mut::<4>().0 {
        px[0] = ((px[0] as f32) * 0.78 + 3.0).round().clamp(0.0, 255.0) as u8;
        px[1] = ((px[1] as f32) * 0.74 + 2.0).round().clamp(0.0, 255.0) as u8;
        px[2] = ((px[2] as f32) * 0.80 + 8.0).round().clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }
    Some((out, accent))
}

// ---------------------------------------------------------------------------------------------
// Textures + Home state (main thread)
// ---------------------------------------------------------------------------------------------

const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_NEAREST: i32 = 0x2600;

extern "C" {
    fn glBindTexture(target: u32, texture: u32);
    fn glTexParameteri(target: u32, pname: u32, param: i32);
}

fn nearest(tex: u32) {
    unsafe {
        glBindTexture(GL_TEXTURE_2D, tex as c_uint);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    }
}

fn upload_nearest(rgba: &[u8], w: u32, h: u32) -> u32 {
    let tex = nuvio_gfx::gfx::upload_rgba(0, w as c_int, h as c_int, rgba.as_ptr());
    nearest(tex);
    tex
}

fn upload_linear(rgba: &[u8], w: u32, h: u32) -> u32 {
    let tex = nuvio_gfx::gfx::upload_rgba(0, w as c_int, h as c_int, rgba.as_ptr());
    unsafe {
        glBindTexture(GL_TEXTURE_2D, tex as c_uint);
        const GL_LINEAR: i32 = 0x2601;
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    }
    tex
}

/// Which control on the Detail sheet owns the arrows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DetailZone {
    Play,
    Restart,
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

const STILL_W: usize = 312;
const STILL_H: usize = 176;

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
    let shared = shared.clone();
    thread::spawn(move || {
        for (id, url) in accepted {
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
            torbox_ui::notify_changed(&shared);
        }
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
    thread::spawn(move || {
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

struct Textures {
    dissolve: u32,
}

static TEXTURES: OnceLock<Textures> = OnceLock::new();

fn build_dissolve_rgba() -> Vec<u8> {
    const DW: usize = 480;
    const DH: usize = 100;
    let mut out = vec![0u8; DW * DH * 4];
    let ground = [0.075, 0.042, 0.082f32];
    for y in 0..DH {
        let t = y as f32 / (DH - 1) as f32;
        let cover = t.powf(1.5) * 1.15 - 0.05;
        for x in 0..DW {
            let noise = noise_at(x, y);
            let dither = (cover + (noise - 0.5) * 0.42).clamp(0.0, 1.0);
            let i = (y * DW + x) * 4;
            out[i] = (ground[0] * 255.0).round() as u8;
            out[i + 1] = (ground[1] * 255.0).round() as u8;
            out[i + 2] = (ground[2] * 255.0).round() as u8;
            out[i + 3] = (dither * 255.0).round() as u8;
        }
    }
    out
}

/// Uploads the Lamplight kit textures. Call once after the GL context exists.
pub fn init() {
    TEXTURES.get_or_init(|| {
        let dissolve = build_dissolve_rgba();
        Textures {
            dissolve: upload_nearest(&dissolve, 480, 100),
        }
    });
}

fn textures() -> &'static Textures {
    TEXTURES
        .get()
        .expect("lamplight::init must run before drawing")
}

struct PlateTextures {
    full: u32,
    rest: u32,
    used: u64,
}

struct SkyTexture {
    tex: u32,
    used: u64,
}

struct StillTexture {
    tex: u32,
    used: u64,
}

struct LogoTexture {
    tex: u32,
    w: u32,
    h: u32,
    used: u64,
}

/// GPU texture budgets: 28 posters (~19 MB) and 4 backdrops (~8 MB) of VRAM; least recently
/// shown titles are evicted first and re-fetched from the byte cache if visited again.
const MAX_PLATES: usize = 28;
const MAX_SKIES: usize = 4;
const MAX_STILLS: usize = 15;
const MAX_LOGOS: usize = 4;

pub struct State {
    now_ms: u32,
    initialized: bool,
    row: usize,
    row_focus: [usize; 3],
    bar_focus: Option<usize>,
    focus_changed_ms: u32,
    sky_shown: Option<String>,
    sky_target: Option<String>,
    /// 0 idle, 1 fading old sky out to black, 2 fading new sky in from black, 3 recovering.
    sky_phase: u8,
    sky_phase_start_ms: u32,
    sky_alpha: f32,
    sky_recover_from: f32,
    was_animating: bool,
    plates: HashMap<String, PlateTextures>,
    skies: HashMap<String, SkyTexture>,
    stills: HashMap<String, StillTexture>,
    logos: HashMap<String, LogoTexture>,
    use_clock: u64,
    dissolve: u32,
    search_result: Option<usize>,
    detail_key: Option<(String, String)>,
    detail_zone: DetailZone,
    detail_source: usize,
    detail_season: usize,
    detail_episode: usize,
    season_memory: HashMap<u32, usize>,
    detail_sources_open: bool,
    detail_video_id: Option<String>,
    logo_wait_start: Option<u32>,
    catalog_focus: [usize; 2],
    search_kept: Option<usize>,
    splash_start: Option<u32>,
    splash_release: Option<u32>,
    splash_done: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            now_ms: 0,
            initialized: false,
            row: 0,
            row_focus: [0, 0, 0],
            bar_focus: None,
            focus_changed_ms: 0,
            sky_shown: None,
            sky_target: None,
            sky_phase: 0,
            sky_phase_start_ms: 0,
            sky_alpha: 1.0,
            sky_recover_from: 1.0,
            was_animating: false,
            plates: HashMap::new(),
            skies: HashMap::new(),
            stills: HashMap::new(),
            logos: HashMap::new(),
            use_clock: 0,
            dissolve: 0,
            search_result: None,
            detail_key: None,
            detail_zone: DetailZone::Play,
            detail_source: 0,
            detail_season: 0,
            detail_episode: 0,
            season_memory: HashMap::new(),
            detail_sources_open: false,
            detail_video_id: None,
            logo_wait_start: None,
            catalog_focus: [0, 0],
            search_kept: None,
            splash_start: None,
            splash_release: None,
            splash_done: false,
        }
    }
}

impl State {
    fn next_clock(&mut self) -> u64 {
        self.use_clock = self.use_clock.wrapping_add(1);
        self.use_clock
    }

    /// Mark a poster texture as used and return its (full, rest) handles.
    fn touch_plate(&mut self, id: &str) -> Option<(u32, u32)> {
        let clock = self.next_clock();
        let tex = self.plates.get_mut(id)?;
        tex.used = clock;
        Some((tex.full, tex.rest))
    }

    /// Mark a backdrop texture as used and return its handle.
    fn touch_sky(&mut self, id: &str) -> Option<u32> {
        let clock = self.next_clock();
        let tex = self.skies.get_mut(id)?;
        tex.used = clock;
        Some(tex.tex)
    }

    /// Keep the GPU texture caches bounded: evict least-recently-used titles and make them
    /// eligible for re-queueing on a later visit.
    pub fn trim_caches(&mut self) {
        let mut evicted_plates: Vec<String> = Vec::new();
        let mut evicted_skies: Vec<String> = Vec::new();
        let mut deleted: Vec<u32> = Vec::new();
        while self.plates.len() > MAX_PLATES {
            let Some(id) = self
                .plates
                .iter()
                .min_by_key(|(_, tex)| tex.used)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            if let Some(tex) = self.plates.remove(&id) {
                deleted.push(tex.full);
                deleted.push(tex.rest);
                evicted_plates.push(id);
            }
        }
        while self.skies.len() > MAX_SKIES {
            let shown = self.sky_shown.as_deref();
            let target = self.sky_target.as_deref();
            let Some(id) = self
                .skies
                .iter()
                .filter(|(id, _)| Some(id.as_str()) != shown && Some(id.as_str()) != target)
                .min_by_key(|(_, tex)| tex.used)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            if let Some(tex) = self.skies.remove(&id) {
                deleted.push(tex.tex);
                evicted_skies.push(id);
            }
        }
        let mut evicted_stills: Vec<String> = Vec::new();
        while self.stills.len() > MAX_STILLS {
            let Some(id) = self
                .stills
                .iter()
                .min_by_key(|(_, tex)| tex.used)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            if let Some(tex) = self.stills.remove(&id) {
                deleted.push(tex.tex);
                evicted_stills.push(id);
            }
        }
        let mut evicted_logos: Vec<String> = Vec::new();
        while self.logos.len() > MAX_LOGOS {
            let Some(id) = self
                .logos
                .iter()
                .min_by_key(|(_, tex)| tex.used)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            if let Some(tex) = self.logos.remove(&id) {
                deleted.push(tex.tex);
                evicted_logos.push(id);
            }
        }
        if !evicted_plates.is_empty()
            || !evicted_skies.is_empty()
            || !evicted_stills.is_empty()
            || !evicted_logos.is_empty()
        {
            let mut store = lock_art();
            for id in &evicted_plates {
                store.uploaded_plates.remove(id);
            }
            for id in &evicted_skies {
                store.uploaded_skies.remove(id);
            }
            for id in &evicted_stills {
                store.uploaded_stills.remove(id);
            }
            for id in &evicted_logos {
                store.uploaded_logos.remove(id);
            }
        }
        for tex in deleted {
            nuvio_gfx::gfx::delete_tex(tex);
        }
    }

    fn touch_still(&mut self, id: &str) -> Option<u32> {
        let clock = self.next_clock();
        let tex = self.stills.get_mut(id)?;
        tex.used = clock;
        Some(tex.tex)
    }

    fn touch_logo(&mut self, id: &str) -> Option<(u32, u32, u32)> {
        let clock = self.next_clock();
        let tex = self.logos.get_mut(id)?;
        tex.used = clock;
        Some((tex.tex, tex.w, tex.h))
    }

    pub fn focus(&self) -> usize {
        self.row_focus[self.row.min(2)]
    }

    pub fn row(&self) -> usize {
        self.row
    }

    pub fn skip_splash(&mut self, now: u32) {
        if self.splash_start.is_some() && self.splash_release.is_none() && !self.splash_done {
            self.splash_release = Some(now);
        }
    }

    /// Home hover/pick: top bar pill first, then the focused open card and the resting posters.
    /// Returns true when the pointer is over a title card (so a click opens it).
    pub fn pointer_home(&mut self, shared: &Shared, x: f32, y: f32) -> bool {
        if let Some(index) = pointer_bar_hit(x, y) {
            self.bar_focus = Some(index);
            return false;
        }
        if (36.0..=112.0).contains(&y) && self.bar_focus.is_some() {
            self.bar_focus = None;
            return false;
        }
        if !(672.0..=996.0).contains(&y) {
            return false;
        }
        self.bar_focus = None;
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
        let focus = self.row_focus[self.row.min(2)].min(items.len().saturating_sub(1));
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
                self.row_focus[self.row.min(2)] = i;
                self.focus_changed_ms = self.now_ms;
                return true;
            }
            rank += 1;
        }
        false
    }

    /// Pointer hover/click on Detail: move focus to whatever control is under `(x, y)` without
    /// starting lookups. Returns true when a focusable control was hit.
    pub fn pointer_detail(&mut self, shared: &Shared, x: f32, y: f32) -> bool {
        let (
            meta,
            seasons,
            rows_len,
            stream_video_id,
            stream_title,
            is_series,
            source_open,
            detail_season,
            detail_episode,
            detail_source,
        ) = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                model.detail.meta.clone(),
                model.detail.seasons.clone(),
                model.detail.rows.len(),
                model.detail.stream_video_id.clone(),
                model.detail.stream_title.clone(),
                model.detail.kind == "series"
                    || model
                        .detail
                        .meta
                        .as_ref()
                        .is_some_and(|m| m.kind == "series"),
                self.detail_sources_open,
                self.detail_season,
                self.detail_episode,
                self.detail_source,
            )
        };
        let Some(meta) = meta else {
            return false;
        };
        // Episode rail (series closed-sheet state).
        if is_series
            && !source_open
            && (622.0..=798.0).contains(&y)
            && (136.0..=1784.0).contains(&x)
        {
            if let Some(season) = seasons.get(detail_season) {
                let len = season.episodes.len();
                if len > 0 {
                    let selected = detail_episode.min(len - 1);
                    let start = selected.saturating_sub(2).min(len.saturating_sub(5));
                    let slot = ((x - 136.0) / 334.0).floor() as usize;
                    let tile_x = 136.0 + slot as f32 * 334.0;
                    if slot < 5 && x <= tile_x + 312.0 {
                        let pos = start + slot;
                        if let Some(&video_idx) = season.episodes.get(pos) {
                            if let Some(video) = meta.videos.get(video_idx) {
                                self.bar_focus = None;
                                self.detail_zone = DetailZone::Episodes;
                                self.season_memory.insert(season.number, pos);
                                // Keep state.detail_video_id aligned for screen preview/OK.
                                self.detail_episode = pos;
                                self.detail_video_id = Some(video.id.clone());
                                return true;
                            }
                        }
                    }
                }
            }
        }
        // Source rows (film: always; series: only while the list is open).
        if (!is_series || source_open)
            && rows_len > 0
            && (604.0..=1010.0).contains(&y)
            && (1104.0..=1784.0).contains(&x)
        {
            let len = rows_len;
            let focus = detail_source.min(len.saturating_sub(1));
            let start = focus.saturating_sub(2).min(len.saturating_sub(5));
            let slot = ((y - 604.0) / 83.0).floor() as usize;
            let idx = start + slot;
            if slot < 5 && idx < len {
                self.bar_focus = None;
                self.detail_zone = DetailZone::Sources;
                self.detail_source = idx;
                return true;
            }
        }
        // Series Sources button (closed sheet).
        if is_series
            && !source_open
            && (1264.0..=1784.0).contains(&x)
            && (940.0..=1008.0).contains(&y)
        {
            self.bar_focus = None;
            self.detail_zone = DetailZone::SourcesButton;
            return true;
        }
        // Play / Restart.
        if (940.0..=1008.0).contains(&y) && (136.0..=500.0).contains(&x) {
            let play_video_id = if is_series {
                stream_video_id.clone()
            } else {
                None
            };
            let label = if is_series {
                stream_title.clone().unwrap_or_default()
            } else {
                String::new()
            };
            let resume = crate::history::resume_for(
                &meta.id,
                play_video_id.as_deref(),
                if is_series {
                    Some(label.as_str())
                } else {
                    None
                },
            )
            .is_some();
            let action = if resume { "Resume" } else { "Play" };
            let play_w = (text_width(action, 30, FACE_BOLD) + 112.0).max(200.0);
            if x <= 136.0 + play_w {
                self.bar_focus = None;
                self.detail_zone = DetailZone::Play;
                return true;
            }
            if resume && x >= 136.0 + play_w + 24.0 && x <= 136.0 + play_w + 92.0 {
                self.bar_focus = None;
                self.detail_zone = DetailZone::Restart;
                return true;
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
        const COLS: usize = 7;
        const POSTER_W: f32 = 216.0;
        const POSTER_H: f32 = 324.0;
        const Y0: f32 = BODY_Y;
        const PITCH_Y: f32 = 394.0;
        if y < Y0 || x < MARGIN || x > MARGIN + CONTENT_W || y > Y0 + PITCH_Y + POSTER_H {
            return None;
        }
        let gap_x = (CONTENT_W - COLS as f32 * POSTER_W) / (COLS as f32 - 1.0);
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
        let selected_row = selected / COLS;
        let total_rows = len.div_ceil(COLS);
        let mut start_row = selected_row.saturating_sub(1);
        if start_row + 2 > total_rows {
            start_row = total_rows.saturating_sub(2);
        }
        let slot_row = ((y - Y0) / PITCH_Y).floor() as usize;
        let col = ((x - MARGIN) / (POSTER_W + gap_x)).floor() as usize;
        let col_x = MARGIN + col as f32 * (POSTER_W + gap_x);
        let slot_y = Y0 + slot_row as f32 * PITCH_Y;
        if col >= COLS
            || !(col_x..col_x + POSTER_W).contains(&x)
            || !(slot_y..slot_y + POSTER_H).contains(&y)
        {
            return None;
        }
        let idx = start_row * COLS + slot_row * COLS + col;
        (idx < len).then_some(idx)
    }

    pub fn bar_focus(&self) -> Option<usize> {
        self.bar_focus
    }

    pub fn set_bar_focus(&mut self, index: Option<usize>) {
        self.bar_focus = index;
    }

    pub fn search_result(&self) -> Option<usize> {
        self.search_result
    }

    pub fn set_search_result(&mut self, index: Option<usize>) {
        self.search_result = index;
        if index.is_some() {
            self.search_kept = index;
        }
    }

    pub fn search_kept(&self) -> Option<usize> {
        self.search_kept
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
        self.detail_zone = zone;
    }

    pub fn set_detail_source(&mut self, index: usize) {
        self.detail_source = index;
    }

    pub fn set_detail_sources_open(&mut self, open: bool) {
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
            self.detail_video_id = None;
            self.logo_wait_start = None;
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
            self.row_focus = [0, 0, 0];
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
        queue_home_window(shared, self.row, self.row_focus[self.row.min(2)]);
        if self.sky_phase != 0 {
            self.sky_recover_from = self.sky_alpha;
            self.sky_phase = 3;
            self.sky_phase_start_ms = now;
        }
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
        queue_home_window(shared, next, self.row_focus[next.min(2)]);
        if self.sky_phase != 0 {
            self.sky_recover_from = self.sky_alpha;
            self.sky_phase = 3;
            self.sky_phase_start_ms = now;
        }
        true
    }

    fn animating(&self, now: u32) -> bool {
        now.wrapping_sub(self.focus_changed_ms) < 180 || self.sky_phase != 0
    }

    pub fn tick(&mut self, now: u32, shared: &Shared) -> bool {
        self.now_ms = now;
        let item = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.ensure_init(&model);
            row_items(&model, self.row)
                .get(self.row_focus[self.row.min(2)])
                .cloned()
        };
        if let Some(item) = item {
            if self.sky_phase == 0 && self.sky_shown.as_deref() != Some(item.id.as_str()) {
                let rest =
                    self.sky_shown.is_none() || now.wrapping_sub(self.focus_changed_ms) >= 300;
                if rest {
                    if sky_ready(&item.id) {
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
        if self.sky_phase == 1 {
            let t = (now.wrapping_sub(self.sky_phase_start_ms) as f32 / 200.0).clamp(0.0, 1.0);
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
            let t = (now.wrapping_sub(self.sky_phase_start_ms) as f32 / 300.0).clamp(0.0, 1.0);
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
        let active = self.animating(now);
        let final_frame = self.was_animating && !active;
        self.was_animating = active;
        // The launch splash needs its own ticks: the release animation and the hold timeout.
        let splash_wait = !self.splash_done
            && self.splash_start.is_some()
            && (self.splash_release.is_some()
                || now.wrapping_sub(self.splash_start.unwrap_or(now)) >= 1500);
        active || final_frame || splash_wait
    }

    fn upload_pending(&mut self) {
        if self.dissolve == 0 {
            self.dissolve = textures().dissolve;
        }
        let mut new_plates: Vec<(String, u32, u32)> = Vec::new();
        let mut new_skies: Vec<(String, u32)> = Vec::new();
        let mut new_stills: Vec<(String, u32)> = Vec::new();
        let mut new_logos: Vec<(String, u32, u32, u32)> = Vec::new();
        {
            let mut store = lock_art();
            let plates = std::mem::take(&mut store.plates);
            for (id, art) in plates {
                if !self.plates.contains_key(&id) {
                    let full = upload_nearest(&art.full, PLATE_W_IMG as u32, PLATE_H_IMG as u32);
                    let rest = upload_nearest(&art.rest, PLATE_W_IMG as u32, PLATE_H_IMG as u32);
                    new_plates.push((id.clone(), full, rest));
                }
                store.uploaded_plates.insert(id);
            }
            let skies = std::mem::take(&mut store.skies);
            for (id, sky) in skies {
                if !self.skies.contains_key(&id) {
                    let tex = upload_nearest(&sky, SKY_W as u32, SKY_H as u32);
                    new_skies.push((id.clone(), tex));
                }
                store.uploaded_skies.insert(id);
            }
            let stills = std::mem::take(&mut store.stills);
            for (id, rgba) in stills {
                if !self.stills.contains_key(&id) {
                    let tex = upload_linear(&rgba, STILL_W as u32, STILL_H as u32);
                    new_stills.push((id.clone(), tex));
                }
                store.uploaded_stills.insert(id);
            }
            let logos = std::mem::take(&mut store.logos);
            for (id, art) in logos {
                if !self.logos.contains_key(&id) {
                    let tex = upload_linear(&art.rgba, art.w, art.h);
                    new_logos.push((id.clone(), tex, art.w, art.h));
                }
                store.uploaded_logos.insert(id);
            }
        }
        let new_art = !new_plates.is_empty()
            || !new_skies.is_empty()
            || !new_stills.is_empty()
            || !new_logos.is_empty();
        for (id, full, rest) in new_plates {
            let used = self.next_clock();
            self.plates.insert(id, PlateTextures { full, rest, used });
        }
        for (id, tex) in new_skies {
            let used = self.next_clock();
            self.skies.insert(id, SkyTexture { tex, used });
        }
        for (id, tex) in new_stills {
            let used = self.next_clock();
            self.stills.insert(id, StillTexture { tex, used });
        }
        for (id, tex, w, h) in new_logos {
            let used = self.next_clock();
            self.logos.insert(id, LogoTexture { tex, w, h, used });
        }
        if new_art {
            crate::profile::mark(&format!(
                "art: upload {} plates, {} skies, {} stills, {} logos",
                self.plates.len(),
                self.skies.len(),
                self.stills.len(),
                self.logos.len()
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

/// Draws the shared top bar. `active` is the current section (0 Home .. 5 Settings); `focused`
/// replaces the active pill with a Fire pill when the bar has focus.
/// Top-bar navigation pill under `(x, y)`, matching `top_bar`'s measured layout.
pub fn pointer_bar_hit(x: f32, y: f32) -> Option<usize> {
    if !(36.0..=112.0).contains(&y) {
        return None;
    }
    let word_size = 26;
    let pad = 24.0;
    let gap = 6.0;
    let widths: Vec<f32> = NAV_LABELS
        .iter()
        .map(|label| text_width(label, word_size, FACE_BOLD))
        .collect();
    let total: f32 = widths.iter().sum::<f32>()
        + NAV_LABELS.len() as f32 * pad * 2.0
        + (NAV_LABELS.len() - 1) as f32 * gap;
    let mut x0 = 960.0 - total * 0.5;
    for (i, width) in widths.iter().enumerate() {
        let pill_w = width + pad * 2.0;
        if (x0..x0 + pill_w).contains(&x) {
            return Some(i);
        }
        x0 += pill_w + gap;
    }
    None
}

pub fn top_bar(p: Painter, active: usize, focused: Option<usize>) {
    let bar = Rect::new(96.0, 36.0, 1728.0, 76.0);
    glass_impl(p, bar, 38.0, focused.is_some(), None, false);

    // Nav words measured so the group stays centred; no brand mark, just navigation and clock.
    let word_size = 26;
    let pad = 24.0;
    let gap = 6.0;
    let widths: Vec<f32> = NAV_LABELS
        .iter()
        .map(|label| text_width(label, word_size, FACE_BOLD))
        .collect();
    let total: f32 = widths.iter().sum::<f32>()
        + NAV_LABELS.len() as f32 * pad * 2.0
        + (NAV_LABELS.len() - 1) as f32 * gap;
    let mut x = 960.0 - total * 0.5;
    for (i, label) in NAV_LABELS.iter().enumerate() {
        let pill = Rect::new(x, 56.0, widths[i] + pad * 2.0, 40.0);
        let is_focused = focused == Some(i);
        let is_active = active == i;
        let text_col = if is_focused {
            p.rect(pill, 20.0, fire(), fire(), 0.0);
            INK
        } else if is_active {
            p.rect(
                pill,
                20.0,
                [1.0, 0.94, 0.86, 0.15],
                [1.0, 0.94, 0.86, 0.11],
                0.0,
            );
            CREAM
        } else {
            SAND
        };
        text_vcenter(p, label, x + pad, 74.0, word_size, text_col, 0, FACE_BOLD);
        x += widths[i] + pad * 2.0 + gap;
    }

    // Clock, right aligned.
    let clock = local_time_text();
    if !clock.is_empty() {
        text_vcenter(
            p,
            &clock,
            CONTENT_RIGHT - 28.0,
            74.0,
            26,
            CREAM,
            2,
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
        .get(state.row_focus[state.row.min(2)])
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
    let is_history = state.row >= 2 || (state.row == 1 && model.home.series.is_empty());
    if is_history {
        if let Some(label) =
            crate::history::progress_label(&crate::history::recent_entries(), &item.id)
        {
            parts.insert(0, label);
        }
    }
    let rows = home_rows(&model);
    let label_for = |row: usize| -> &'static str {
        if row == 0 {
            "Popular movies"
        } else if row == 1 && !model.home.series.is_empty() {
            "Popular series"
        } else {
            "Recently played"
        }
    };
    let row_label = label_for(state.row).to_string();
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
    let t = tint();
    let top = [
        0.050 + t[0] * 0.11,
        0.028 + t[1] * 0.11,
        0.052 + t[2] * 0.11,
        1.0,
    ];
    let bot = [0.020, 0.011, 0.024, 1.0];
    p.rect(Rect::new(0.0, 0.0, W, H), 0.0, top, bot, 0.0);
}

pub fn draw_shell(p: Painter, active: usize, focused: Option<usize>) {
    paint_canvas(p);
    top_bar(p, active, focused);
}

// ---------------------------------------------------------------------------------------------
// Playback controls v3 ("the player is the Detail sheet, lowered") and Stats for nerds.
// Design: docs/PLAYBACK-CONTROLS-V3.md. Drawn above the Starfish hardware video plane.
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
fn fmt_clock_delta(ms: i64) -> String {
    let sign = if ms >= 0 { "+" } else { "-" };
    format!("{sign}{}", fmt_clock(ms.abs()))
}

#[cfg(feature = "wayland")]
fn wall_after(secs: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + secs;
    let t = now as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return String::new();
    }
    let h24 = tm.tm_hour;
    let h12 = if h24 % 12 == 0 { 12 } else { h24 % 12 };
    format!("{h12}:{:02}", tm.tm_min)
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
fn pretty_audio_codec(codec: Option<&str>) -> &'static str {
    let lower = codec.unwrap_or("").to_ascii_lowercase();
    match lower.as_str() {
        "eac3" | "e-ac3" | "e-ac-3" | "ec-3" => "Dolby Digital Plus",
        "ac3" | "ac-3" => "Dolby Digital",
        "truehd" => "Dolby TrueHD",
        "dts-hd" | "dtshd" => "DTS-HD",
        "dts" => "DTS",
        "aac" => "AAC",
        "flac" => "FLAC",
        "opus" => "Opus",
        "mp3" => "MP3",
        "pcm" => "PCM",
        _ => "Audio",
    }
}

#[cfg(feature = "wayland")]
fn compact_audio_codec(codec: Option<&str>) -> &'static str {
    let lower = codec.unwrap_or("").to_ascii_lowercase();
    match lower.as_str() {
        "eac3" | "e-ac3" | "e-ac-3" | "ec-3" => "DD+",
        "ac3" | "ac-3" => "DD",
        "truehd" => "TrueHD",
        "dts-hd" | "dtshd" => "DTS-HD",
        "dts" => "DTS",
        "aac" => "AAC",
        "flac" => "FLAC",
        "opus" => "Opus",
        "mp3" => "MP3",
        _ => "",
    }
}

#[cfg(feature = "wayland")]
fn audio_track_detail(track: &nuvio_play_uri::uriprobe_drive::AudioTrack) -> String {
    let mut parts = Vec::new();
    let codec = pretty_audio_codec(track.codec.as_deref());
    if codec != "Audio" {
        parts.push(codec.to_string());
    }
    let ch = channels_name(track.channels);
    if !ch.is_empty() {
        parts.push(ch.to_string());
    }
    parts.join(" ")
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
fn audio_key_label(view: &crate::controls::ControlsView<'_>) -> String {
    if view.audio_tracks.is_empty() {
        return "Audio".to_string();
    }
    let idx = view
        .selected_audio
        .unwrap_or(0)
        .min(view.audio_tracks.len() - 1);
    let track = &view.audio_tracks[idx];
    let lang = language_name(track.language.as_deref());
    let ch = channels_name(track.channels);
    let mut parts = Vec::new();
    if !lang.is_empty() {
        parts.push(lang);
    }
    if !ch.is_empty() {
        parts.push(ch.to_string());
    }
    if parts.is_empty() {
        parts.push(audio_track_name(track, idx));
    }
    parts.join(" ")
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
fn subtitles_key_label(view: &crate::controls::ControlsView<'_>) -> String {
    if view.subtitles_enabled {
        if let Some(track) = view
            .selected_subtitle
            .and_then(|i| view.subtitle_tracks.get(i))
        {
            return subtitle_track_name(track);
        }
    }
    "Off".to_string()
}

#[cfg(feature = "wayland")]
fn player_glass(p: Painter, r: Rect, radius: f32, tint: [f32; 4], hdr: bool) {
    let (top_a, bot_a) = if hdr { (0.96, 0.976) } else { (0.90, 0.94) };
    let k = if hdr { 0.4 } else { 1.0 };
    let top = [
        0.22 * 0.80 + tint[0] * 0.124 + 0.03,
        0.14 * 0.80 + tint[1] * 0.124 + 0.03,
        0.19 * 0.80 + tint[2] * 0.124 + 0.03,
        1.0 - (1.0 - top_a) * k,
    ];
    let bot = [
        0.11 * 0.84 + tint[0] * 0.08,
        0.065 * 0.84 + tint[1] * 0.08,
        0.12 * 0.84 + tint[2] * 0.08,
        1.0 - (1.0 - bot_a) * k,
    ];
    p.rect_rimmed_w(r, radius, top, bot, [1.0, 0.94, 0.86, 0.12], 0.30, 1.4);
}

#[cfg(feature = "wayland")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyLook {
    Rest,
    Focus,
    On,
    Off,
}

#[cfg(feature = "wayland")]
fn player_key(p: Painter, r: Rect, look: KeyLook, wash: f32) -> [f32; 4] {
    if look == KeyLook::Focus {
        p.shadow_outside(r, r.h * 0.5, 26.0, 4.0, with_alpha(fire(), 0.30));
        p.rect(r, r.h * 0.5, fire(), fire(), 0.0);
        return INK;
    }
    let a = if look == KeyLook::Off { 0.03 } else { wash };
    p.rect(
        r,
        r.h * 0.5,
        [1.0, 0.94, 0.86, a],
        [1.0, 0.94, 0.86, a * 0.6],
        0.0,
    );
    p.rring(
        r,
        r.h * 0.5,
        if look == KeyLook::On { 3.0 } else { 1.4 },
        with_alpha(CREAM, if look == KeyLook::On { 1.0 } else { 0.13 }),
    );
    if look == KeyLook::Off {
        with_alpha(CREAM, 0.36)
    } else {
        CREAM
    }
}

#[cfg(feature = "wayland")]
fn player_lamp(p: Painter, x: f32, y: f32) {
    p.shadow_outside(
        Rect::new(x - 10.0, y - 10.0, 20.0, 20.0),
        10.0,
        18.0,
        0.0,
        with_alpha(fire(), 0.50),
    );
    p.rect(
        Rect::new(x - 11.0, y - 11.0, 22.0, 22.0),
        11.0,
        fire(),
        fire(),
        0.0,
    );
    p.rect(
        Rect::new(x - 4.0, y - 4.0, 8.0, 8.0),
        4.0,
        CREAM,
        CREAM,
        0.0,
    );
}

#[cfg(feature = "wayland")]
fn player_bead(p: Painter, x: f32, y: f32) {
    p.rect(
        Rect::new(x - 9.0, y - 9.0, 18.0, 18.0),
        9.0,
        [0.075, 0.042, 0.082, 0.95],
        [0.075, 0.042, 0.082, 0.95],
        0.0,
    );
    p.rect(
        Rect::new(x - 6.0, y - 6.0, 12.0, 12.0),
        6.0,
        CREAM,
        CREAM,
        0.0,
    );
}

#[cfg(feature = "wayland")]
#[allow(clippy::too_many_arguments)]
fn player_groove(
    p: Painter,
    x0: f32,
    x1: f32,
    y: f32,
    at: f32,
    buffered: Option<f32>,
    target: Option<f32>,
    focused: bool,
    sweep: bool,
    anim_ms: u32,
) -> f32 {
    let h = if focused || target.is_some() {
        20.0
    } else {
        10.0
    };
    let w = x1 - x0;
    let t = y - h * 0.5;
    let at = at.clamp(0.0, 1.0);
    let px = x0 + w * at;
    p.rect_rimmed_w(
        Rect::new(x0, t, w, h),
        h * 0.5,
        [0.030, 0.016, 0.034, 0.80],
        [0.030, 0.016, 0.034, 0.80],
        [1.0, 0.94, 0.86, 0.22],
        0.5,
        1.4,
    );
    if let Some(frac) = buffered {
        let bw = w * frac.clamp(0.0, 1.0);
        if bw > 1.0 {
            p.rect(
                Rect::new(x0, t, bw.max(h), h),
                h * 0.5,
                with_alpha(CREAM, 0.30),
                with_alpha(CREAM, 0.30),
                0.0,
            );
        }
    }
    if sweep {
        let phase = anim_ms % 1800;
        if phase < 1400 {
            let f = phase as f32 / 1400.0;
            let sx = x0 + (w - 140.0) * f;
            p.rect(
                Rect::new(sx, t + 1.0, 140.0, h - 2.0),
                (h - 2.0) * 0.5,
                with_alpha(CREAM, 0.0),
                with_alpha(CREAM, 0.0),
                0.0,
            );
            let seg = Rect::new(sx, t + 1.0, 140.0, h - 2.0);
            p.clip(seg);
            p.rect(
                seg,
                (h - 2.0) * 0.5,
                with_alpha(CREAM, 0.26),
                with_alpha(CREAM, 0.26),
                0.0,
            );
            p.clip_clear();
        }
    }
    if px > x0 + 0.5 {
        let played = Rect::new(x0, t, px - x0, h);
        p.clip(played);
        p.grad4(
            Rect::new(x0, t, w, h),
            [
                [1.0, 0.86, 0.69, 0.40],
                [1.0, 0.88, 0.72, 0.55],
                [1.0, 0.93, 0.84, 0.90],
                [1.0, 0.95, 0.88, 0.94],
            ],
        );
        p.clip_clear();
    }
    if let Some(tf) = target {
        let tx = x0 + w * tf.clamp(0.0, 1.0);
        p.rect(
            Rect::new(px.min(tx), t, (tx - px).abs(), h),
            0.0,
            [1.0, 0.667, 0.298, 0.66],
            [1.0, 0.667, 0.298, 0.66],
            0.0,
        );
        p.rect(
            Rect::new(px - 6.0, y - 19.0, 12.0, 38.0),
            6.0,
            [0.075, 0.042, 0.082, 0.92],
            [0.075, 0.042, 0.082, 0.92],
            0.0,
        );
        p.rect(
            Rect::new(px - 3.0, y - 16.0, 6.0, 32.0),
            3.0,
            CREAM,
            CREAM,
            0.0,
        );
        player_lamp(p, tx, y);
        tx
    } else {
        if focused {
            player_lamp(p, px, y);
        } else {
            player_bead(p, px, y);
        }
        px
    }
}

#[cfg(feature = "wayland")]
fn player_tape(p: Painter, x0: f32, x1: f32, y: f32, at_secs: f32, focused: bool) {
    let h = if focused { 20.0 } else { 10.0 };
    let w = x1 - x0;
    let t = y - h * 0.5;
    p.rect_rimmed_w(
        Rect::new(x0, t, w, h),
        h * 0.5,
        [0.030, 0.016, 0.034, 0.80],
        [0.030, 0.016, 0.034, 0.80],
        [1.0, 0.94, 0.86, 0.22],
        0.5,
        1.4,
    );
    let x = (x0 + (at_secs / 60.0) * 60.0).min(x0 + w * 0.5);
    let px = x;
    if px > x0 + 0.5 {
        p.rect(Rect::new(x0, t, px - x0, h), h * 0.5, CREAM, CREAM, 0.0);
    }
    let minutes = (at_secs / 60.0).floor() as i64;
    for m in (minutes - 15)..=(minutes + 15) {
        let tx = x + (m as f32 * 60.0 - at_secs);
        if tx > x0 + 12.0 && tx < x1 - 12.0 && (tx - x).abs() > 30.0 {
            let big = m % 5 == 0;
            let col = if tx < x && tx > x0 + 100.0 {
                with_alpha(INK, 0.60)
            } else {
                with_alpha(CREAM, 0.50)
            };
            p.rect(
                Rect::new(
                    tx - 1.5,
                    y - if big { h * 0.5 } else { h * 0.25 },
                    3.0,
                    if big { h } else { h * 0.5 },
                ),
                1.0,
                col,
                col,
                0.0,
            );
        }
    }
    if focused {
        player_lamp(p, x, y);
    } else {
        player_bead(p, x, y);
    }
}

#[cfg(feature = "wayland")]
fn player_words(p: Painter, x: f32, one: &str, two: &str, alert: bool) {
    const WORD1_Y: f32 = 960.0;
    const WORD2_Y: f32 = 993.0;
    let tx = if alert {
        nuvio_ui::icons::draw(
            p,
            nuvio_ui::icons::Icon::Alert,
            Rect::new(x, WORD1_Y - 15.0, 30.0, 30.0),
            [0.945, 0.753, 0.369, 1.0],
        );
        x + 42.0
    } else {
        x
    };
    let one = ellipsis_to_fit(one, 28, FACE_BOLD, 490.0);
    text_vcenter(p, &one, tx, WORD1_Y, 28, CREAM, 0, FACE_BOLD);
    if !two.is_empty() {
        let two = ellipsis_to_fit(two, 26, FACE_MED, 490.0);
        text_vcenter(p, &two, x, WORD2_Y, 26, SAND, 0, FACE_MED);
    }
}

#[cfg(feature = "wayland")]
fn player_header(p: Painter, view: &crate::controls::ControlsView<'_>) {
    const L: f32 = 136.0;
    const R: f32 = 1784.0;
    const HEAD_Y: f32 = 844.0;
    let title = fit_title(view.title, 34, FACE_BOLD, 760.0).0;
    text_vcenter(p, &title, L, HEAD_Y, 34, CREAM, 0, FACE_BOLD);
    let title_w = text_width(&title, 34, FACE_BOLD);
    let facts_x = L + title_w + 26.0;
    let duration = view.duration_ms.filter(|d| *d > 0);
    let pos = view.reported_ms.or(view.elapsed_ms).unwrap_or(0).max(0);
    let clock = wall_after(0);
    let (ends, clock_x) = if let Some(dur) = duration {
        let remaining = (dur - pos).max(0) / 1000;
        let ends = format!("Ends {}", wall_after(remaining));
        (ends.clone(), R - text_width(&ends, 26, FACE_BOLD) - 24.0)
    } else {
        (String::new(), R)
    };
    if !ends.is_empty() {
        text_vcenter(p, &ends, R, HEAD_Y, 26, CREAM, 2, FACE_BOLD);
    }
    text_vcenter(p, &clock, clock_x, HEAD_Y, 26, SAND, 2, FACE_MED);
    let clock_w = text_width(&clock, 26, FACE_MED);
    let facts_limit = clock_x - clock_w - 40.0 - facts_x;
    if facts_limit > 40.0 && !view.facts.is_empty() {
        let facts = ellipsis_to_fit(view.facts, 26, FACE_MED, facts_limit);
        text_vcenter(p, &facts, facts_x, HEAD_Y, 26, SAND, 0, FACE_MED);
    }
}

#[cfg(feature = "wayland")]
fn player_key_look(focused: bool, in_use: bool, off: bool) -> KeyLook {
    if focused {
        KeyLook::Focus
    } else if off {
        KeyLook::Off
    } else if in_use {
        KeyLook::On
    } else {
        KeyLook::Rest
    }
}

#[cfg(feature = "wayland")]
fn player_labelled_key(
    p: Painter,
    r: Rect,
    look: KeyLook,
    icon: nuvio_ui::icons::Icon,
    label: &str,
    size: c_int,
) {
    let ink = player_key(p, r, look, 0.10);
    let cy = r.y + r.h * 0.5;
    let label = ellipsis_to_fit(label, size, FACE_BOLD, r.w - 82.0);
    let label_w = text_width(&label, size, FACE_BOLD);
    let x0 = r.x + (r.w - 44.0 - label_w) * 0.5;
    nuvio_ui::icons::draw(p, icon, Rect::new(x0, cy - 17.0, 34.0, 34.0), ink);
    text_vcenter(p, &label, x0 + 44.0, cy, size, ink, 0, FACE_BOLD);
}

#[cfg(feature = "wayland")]
fn player_keys(p: Painter, view: &crate::controls::ControlsView<'_>) {
    use crate::controls::{
        Mode, StatsMode, TrackKind, FOCUS_AUDIO, FOCUS_BACK10, FOCUS_FORWARD30, FOCUS_PLAY,
        FOCUS_STATS, FOCUS_SUBTITLES,
    };
    const KEY_Y: f32 = 940.0;
    const KEY_H: f32 = 68.0;
    let focus = view.focus;
    let off = view.starting;
    let paused = view.paused;

    // Play / Pause: where Detail's Play sat.
    let play_r = Rect::new(136.0, KEY_Y, 200.0, KEY_H);
    let play_look = player_key_look(focus == FOCUS_PLAY, false, off && !paused);
    let ink = player_key(p, play_r, play_look, 0.16);
    let label = if paused { "Play" } else { "Pause" };
    let label_w = text_width(label, 30, FACE_BOLD);
    let content_w = 44.0 + label_w;
    let x0 = play_r.x + (play_r.w - content_w) * 0.5;
    nuvio_ui::icons::draw(
        p,
        if paused {
            nuvio_ui::icons::Icon::Play
        } else {
            nuvio_ui::icons::Icon::Pause
        },
        Rect::new(x0, KEY_Y + 17.0, 34.0, 34.0),
        ink,
    );
    text_vcenter(p, label, x0 + 44.0, KEY_Y + 34.0, 30, ink, 0, FACE_BOLD);

    // Back 10 / Forward 30.
    for (x, focused, is_back) in [
        (352.0f32, FOCUS_BACK10, true),
        (436.0, FOCUS_FORWARD30, false),
    ] {
        let r = Rect::new(x, KEY_Y, 68.0, KEY_H);
        let look = player_key_look(focus == focused, false, off);
        let ink = player_key(p, r, look, 0.10);
        let cy = KEY_Y + KEY_H * 0.5;
        nuvio_ui::icons::draw(
            p,
            if is_back {
                nuvio_ui::icons::Icon::SkipBack
            } else {
                nuvio_ui::icons::Icon::SkipForward
            },
            Rect::new(x + 34.0 - 28.0, cy - 31.0, 56.0, 56.0),
            ink,
        );
        text_vcenter(
            p,
            if is_back { "10" } else { "30" },
            x + 34.0,
            cy + 21.0,
            22,
            ink,
            1,
            FACE_BOLD,
        );
    }

    let audio_label = audio_key_label(view);
    let subs_label = subtitles_key_label(view);
    let audio_in_use = matches!(view.picker, Some((TrackKind::Audio, _, _)));
    let subs_in_use = matches!(view.picker, Some((TrackKind::Subtitles, _, _)));
    let audio_off = off || view.audio_tracks.is_empty();
    let subs_off = off || view.subtitle_tracks.is_empty();
    player_labelled_key(
        p,
        Rect::new(1072.0, KEY_Y, 296.0, KEY_H),
        player_key_look(focus == FOCUS_AUDIO, audio_in_use, audio_off),
        nuvio_ui::icons::Icon::Audio,
        &audio_label,
        26,
    );
    player_labelled_key(
        p,
        Rect::new(1384.0, KEY_Y, 232.0, KEY_H),
        player_key_look(focus == FOCUS_SUBTITLES, subs_in_use, subs_off),
        nuvio_ui::icons::Icon::Cc,
        &subs_label,
        26,
    );
    let stats_look = if focus == FOCUS_STATS {
        KeyLook::Focus
    } else if view.stats != StatsMode::Off {
        KeyLook::On
    } else {
        KeyLook::Rest
    };
    player_labelled_key(
        p,
        Rect::new(1632.0, KEY_Y, 152.0, KEY_H),
        stats_look,
        nuvio_ui::icons::Icon::Info,
        "Stats",
        26,
    );
    let _ = Mode::Hidden;
}

#[cfg(feature = "wayland")]
fn draw_player_sheet(p: Painter, view: &crate::controls::ControlsView<'_>) {
    use crate::controls::{Mode, FOCUS_LINE};
    const SHEET: (f32, f32, f32, f32, f32) = (96.0, 800.0, 1728.0, 232.0, 32.0);
    const L: f32 = 136.0;
    const R: f32 = 1784.0;
    const LINE_Y: f32 = 892.0;
    let (x, y, w, h, rad) = SHEET;
    player_glass(p, Rect::new(x, y, w, h), rad, view.tint, view.hdr);
    player_header(p, view);
    let duration = view.duration_ms.filter(|d| *d > 0);
    let pos = view.elapsed_ms.unwrap_or(0).max(0);
    let real = view.reported_ms.or(view.elapsed_ms).unwrap_or(0).max(0);
    let line_focus = view.focus == FOCUS_LINE;
    let left_text;
    if let Some(dur) = duration {
        let at = pos as f32 / dur as f32;
        let buffered = view
            .buffered_end_ms
            .map(|end| (end as f32 / dur as f32).clamp(0.0, 1.0));
        player_groove(
            p,
            L,
            R,
            LINE_Y,
            at,
            buffered,
            None,
            line_focus,
            view.loading && view.mode == Mode::Full,
            view.anim_ms,
        );
        left_text = format!("{} left", fmt_clock((dur - pos).max(0)));
    } else {
        player_tape(p, L, R, LINE_Y, pos as f32 / 1000.0, line_focus);
        left_text = "Length not known".to_string();
    }

    // Words.
    let (one, two, alert) = if let Some(note) = view.notice {
        let two = match note {
            "Couldn't jump" => format!("Still at {}", fmt_clock(real)),
            "Couldn't pause" => "Still playing".to_string(),
            "Couldn't play" => "Still paused".to_string(),
            "Couldn't change audio" => format!("Still {}", audio_key_label(view)),
            "Couldn't change subtitles" => format!("Still {}", subtitles_key_label(view)),
            _ => String::new(),
        };
        (note.to_string(), two, true)
    } else if view.starting {
        ("Starting".to_string(), view.facts.to_string(), false)
    } else if view.loading && view.mode == Mode::Full {
        let pct = view
            .buffer_percent
            .map(|p| format!(" {p}%"))
            .unwrap_or_default();
        let two = if duration.is_some() {
            format!(
                "{}  ·  {}",
                fmt_clock(real),
                if left_text.ends_with("left") {
                    left_text.clone()
                } else {
                    String::new()
                }
            )
        } else {
            fmt_clock(real)
        };
        (format!("Loading{pct}"), two, false)
    } else if view.paused {
        (
            format!("Paused at {}", fmt_clock(pos)),
            left_text.clone(),
            false,
        )
    } else {
        (fmt_clock(pos), left_text.clone(), false)
    };
    player_words(p, 536.0, &one, &two, alert);
    player_keys(p, view);
}

#[cfg(feature = "wayland")]
fn draw_player_scrub(p: Painter, view: &crate::controls::ControlsView<'_>) {
    const L: f32 = 136.0;
    const R: f32 = 1784.0;
    const LINE_Y: f32 = 892.0;
    player_glass(
        p,
        Rect::new(96.0, 800.0, 1728.0, 232.0),
        32.0,
        view.tint,
        view.hdr,
    );
    let duration = view.duration_ms.filter(|d| *d > 0);
    let target = view.elapsed_ms.unwrap_or(0).max(0);
    let real = view
        .reported_ms
        .or(view.elapsed_ms)
        .unwrap_or(target)
        .max(0);
    let (tx, dur_label) = if let Some(dur) = duration {
        let buffered = view
            .buffered_end_ms
            .map(|end| (end as f32 / dur as f32).clamp(0.0, 1.0));
        let tx = player_groove(
            p,
            L,
            R,
            LINE_Y,
            real as f32 / dur as f32,
            buffered,
            Some(target as f32 / dur as f32),
            true,
            false,
            view.anim_ms,
        );
        (tx, format!("{} left", fmt_clock((dur - target).max(0))))
    } else {
        player_tape(p, L, R, LINE_Y, target as f32 / 1000.0, true);
        (
            L + ((target as f32 / 1000.0).min(480.0)),
            "Length not known".to_string(),
        )
    };
    let big = fmt_clock(target);
    let delta = fmt_clock_delta(target - real);
    let big_w = text_width(&big, 42, FACE_BOLD);
    let small_w = text_width(&delta, 28, FACE_MED);
    let total = big_w + 16.0 + small_w;
    let x = (tx - total * 0.5).clamp(L, R - total);
    text_vcenter(p, &big, x, 840.0, 42, CREAM, 0, FACE_BOLD);
    text_vcenter(p, &delta, x + big_w + 16.0, 841.0, 28, SAND, 0, FACE_MED);
    let mut hx = L;
    let hint = format!("Jump to {}", fmt_clock(target));
    let w1 = text_width("OK", 28, FACE_BOLD);
    text_vcenter(p, "OK", hx, 974.0, 28, CREAM, 0, FACE_BOLD);
    hx += w1 + 14.0;
    let w2 = text_width(&hint, 28, FACE_MED);
    text_vcenter(p, &hint, hx, 974.0, 28, SAND, 0, FACE_MED);
    hx += w2 + 64.0;
    let stay = format!("Stay at {}", fmt_clock(real));
    text_vcenter(p, "Back", hx, 974.0, 28, CREAM, 0, FACE_BOLD);
    hx += text_width("Back", 28, FACE_BOLD) + 14.0;
    text_vcenter(p, &stay, hx, 974.0, 28, SAND, 0, FACE_MED);
    let _ = dur_label;
}

#[cfg(feature = "wayland")]
fn draw_player_strip(p: Painter, view: &crate::controls::ControlsView<'_>) {
    const L: f32 = 136.0;
    const R: f32 = 1784.0;
    const STRIP_Y: f32 = 986.0;
    const X0: f32 = 440.0;
    const X1: f32 = 1540.0;
    player_glass(
        p,
        Rect::new(96.0, 940.0, 1728.0, 92.0),
        32.0,
        view.tint,
        view.hdr,
    );
    let duration = view.duration_ms.filter(|d| *d > 0);
    let target = view.elapsed_ms.unwrap_or(0).max(0);
    let real = view
        .reported_ms
        .or(view.elapsed_ms)
        .unwrap_or(target)
        .max(0);
    if view.loading && view.mode == crate::controls::Mode::Peek {
        text_vcenter(p, "Loading", L, STRIP_Y, 30, CREAM, 0, FACE_BOLD);
        if let Some(pct) = view.buffer_percent {
            text_vcenter(
                p,
                &format!("{pct}%"),
                L + 118.0,
                STRIP_Y,
                26,
                SAND,
                0,
                FACE_MED,
            );
        }
        if let Some(dur) = duration {
            let left = format!("{} left", fmt_clock((dur - real).max(0)));
            text_vcenter(p, &left, R, STRIP_Y, 26, SAND, 2, FACE_MED);
            let at = real as f32 / dur as f32;
            let buffered = view
                .buffered_end_ms
                .map(|end| (end as f32 / dur as f32).clamp(0.0, 1.0));
            player_groove(
                p,
                X0,
                X1,
                STRIP_Y,
                at,
                buffered,
                None,
                false,
                true,
                view.anim_ms,
            );
        }
        return;
    }
    let clock = fmt_clock(target);
    text_vcenter(p, &clock, L, STRIP_Y, 32, CREAM, 0, FACE_BOLD);
    let w = text_width(&clock, 32, FACE_BOLD);
    let delta = fmt_clock_delta(target - real);
    text_vcenter(p, &delta, L + w + 16.0, STRIP_Y, 26, SAND, 0, FACE_MED);
    if let Some(dur) = duration {
        let left = format!("{} left", fmt_clock((dur - target).max(0)));
        text_vcenter(p, &left, R, STRIP_Y, 26, SAND, 2, FACE_MED);
        let at = real as f32 / dur as f32;
        let tf = target as f32 / dur as f32;
        let buffered = view
            .buffered_end_ms
            .map(|end| (end as f32 / dur as f32).clamp(0.0, 1.0));
        player_groove(
            p,
            X0,
            X1,
            STRIP_Y,
            at,
            buffered,
            Some(tf),
            false,
            false,
            view.anim_ms,
        );
    } else {
        player_tape(p, X0, X1, STRIP_Y, global_tape_seconds(target, real), false);
        text_vcenter(p, "Length not known", R, STRIP_Y, 26, SAND, 2, FACE_MED);
    }
}

#[cfg(feature = "wayland")]
fn global_tape_seconds(target: i64, real: i64) -> f32 {
    // A jump on an unknown-length stream: anchor the visible tape on the real position.
    let _ = target;
    real.max(0) as f32 / 1000.0
}

#[cfg(feature = "wayland")]
fn draw_player_pill(p: Painter, view: &crate::controls::ControlsView<'_>) {
    let pos = view.reported_ms.or(view.elapsed_ms).unwrap_or(0).max(0);
    let clock = fmt_clock(pos);
    let w =
        68.0 + text_width("Paused", 28, FACE_MED) + 16.0 + text_width(&clock, 28, FACE_BOLD) + 30.0;
    player_glass(
        p,
        Rect::new(96.0, 964.0, w, 68.0),
        34.0,
        view.tint,
        view.hdr,
    );
    nuvio_ui::icons::draw(
        p,
        nuvio_ui::icons::Icon::Pause,
        Rect::new(96.0 + 38.0 - 16.0, 998.0 - 16.0, 32.0, 32.0),
        CREAM,
    );
    text_vcenter(p, "Paused", 164.0, 998.0, 28, CREAM, 0, FACE_MED);
    let x = 164.0 + text_width("Paused", 28, FACE_MED) + 16.0;
    text_vcenter(p, &clock, x, 998.0, 28, SAND, 0, FACE_BOLD);
}

#[cfg(feature = "wayland")]
fn draw_player_picker(p: Painter, view: &crate::controls::ControlsView<'_>) {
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
                    audio_track_detail(track),
                    view.selected_audio == Some(i),
                ));
            }
        }
        TrackKind::Subtitles => {
            rows.push(("Off".to_string(), String::new(), !view.subtitles_enabled));
            for (i, track) in view.subtitle_tracks.iter().enumerate() {
                let note = track
                    .codec
                    .as_deref()
                    .map(|c| c.to_ascii_uppercase())
                    .unwrap_or_default();
                rows.push((
                    subtitle_track_name(track),
                    note,
                    view.subtitles_enabled && view.selected_subtitle == Some(i),
                ));
            }
        }
    }
    if rows.is_empty() {
        return;
    }
    const PICK_X: f32 = 1104.0;
    const PICK_W: f32 = 720.0;
    const PICK_END: f32 = 784.0;
    let visible = rows.len().min(6);
    let h = 76.0 + visible as f32 * 76.0 + 12.0;
    let y = PICK_END - h;
    player_glass(
        p,
        Rect::new(PICK_X, y, PICK_W, h),
        32.0,
        view.tint,
        view.hdr,
    );
    let title = match kind {
        TrackKind::Audio => "Audio",
        TrackKind::Subtitles => "Subtitles",
    };
    text_vcenter(p, title, PICK_X + 32.0, y + 42.0, 30, CREAM, 0, FACE_BOLD);
    let total = match kind {
        TrackKind::Audio => view.audio_tracks.len(),
        TrackKind::Subtitles => view.subtitle_tracks.len(),
    };
    let count = format!("{total} tracks");
    text_vcenter(
        p,
        &count,
        PICK_X + PICK_W - 32.0,
        y + 42.0,
        26,
        SAND,
        2,
        FACE_MED,
    );
    let top = top.min(rows.len().saturating_sub(visible));
    for i in 0..visible {
        let idx = top + i;
        let Some((name, note, playing)) = rows.get(idx) else {
            break;
        };
        let ry = y + 76.0 + i as f32 * 76.0;
        let x = PICK_X + 20.0;
        let w = PICK_W - 40.0;
        let lit = idx == focus;
        let r = Rect::new(x, ry, w, 68.0);
        if lit {
            p.shadow_outside(r, 20.0, 26.0, 4.0, with_alpha(fire(), 0.28));
            p.rect(r, 20.0, fire(), fire(), 0.0);
        } else {
            p.rect(
                r,
                20.0,
                [1.0, 0.94, 0.86, 0.075],
                [1.0, 0.94, 0.86, 0.045],
                0.0,
            );
            p.rring(
                r,
                20.0,
                if *playing { 3.0 } else { 1.4 },
                with_alpha(CREAM, if *playing { 1.0 } else { 0.12 }),
            );
        }
        if *playing {
            let disc = Rect::new(x + 36.0 - 17.0, ry + 34.0 - 17.0, 34.0, 34.0);
            p.rect(
                disc,
                17.0,
                if lit { INK } else { CREAM },
                if lit { INK } else { CREAM },
                0.0,
            );
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Check,
                Rect::new(x + 36.0 - 12.0, ry + 34.0 - 12.0, 24.0, 24.0),
                if lit { CREAM } else { INK },
            );
        }
        let ink = if lit { INK } else { CREAM };
        let sub_ink = if lit { INK } else { SAND };
        let name = ellipsis_to_fit(name, 28, FACE_MED, w - 150.0);
        text_vcenter(
            p,
            &name,
            x + 72.0,
            ry + if note.is_empty() { 34.0 } else { 21.0 },
            28,
            ink,
            0,
            FACE_MED,
        );
        if !note.is_empty() {
            let note = ellipsis_to_fit(note, 24, FACE_MED, w - 150.0);
            text_vcenter(p, &note, x + 72.0, ry + 50.0, 24, sub_ink, 0, FACE_MED);
        }
    }
}

/// Computed stats values shared by the compact bar and the full panel.
#[cfg(feature = "wayland")]
struct StatsData {
    says_picture: String,
    says_colour: String,
    says_sound: String,
    says_size: String,
    says_bitrate: String,
    plays_picture: String,
    plays_colour: String,
    plays_fps: String,
    plays_sound: String,
    plays_bitrate: String,
    bar_sound: String,
    buffer_short: String,
    buffer_long: String,
    waits_short: String,
    waits_long: String,
    state: String,
    position: String,
    start_ms: Option<i64>,
    last_jump_ms: Option<i64>,
    audio: String,
    subtitles: String,
    link: String,
    tv: String,
    color_warn: bool,
    picture_warn: bool,
}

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
fn format_secs1(ms: i64) -> String {
    format!("{:.1} s", ms.max(0) as f64 / 1000.0)
}

#[cfg(feature = "wayland")]
fn compute_stats(view: &crate::controls::ControlsView<'_>) -> StatsData {
    let source = view.source;
    let says_picture = source
        .map(|s| s.resolution.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "–".to_string());
    let says_colour = source
        .map(|s| source_colour(&s.hdr))
        .unwrap_or_else(|| "–".to_string());
    let says_sound = source
        .map(|s| source_sound(&s.audio))
        .unwrap_or_else(|| "–".to_string());
    let says_size = source
        .map(|s| s.size.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "–".to_string());
    let duration = view.duration_ms.filter(|d| *d > 0);
    let says_bitrate = source
        .filter(|s| !s.size.is_empty())
        .and_then(|s| parse_size_bytes(&s.size))
        .and_then(|bytes| {
            duration.map(|dur| {
                let secs = dur as f64 / 1000.0;
                if secs > 0.0 {
                    format!("{:.0} Mb/s average", bytes * 8.0 / secs / 1_000_000.0)
                } else {
                    "–".to_string()
                }
            })
        })
        .unwrap_or_else(|| "–".to_string());

    let video = view.video;
    let plays_picture = match video.and_then(|v| {
        let w = v.width?;
        let h = v.height?;
        let codec = v
            .codec
            .as_deref()
            .map(|c| match c {
                "H265" => "HEVC",
                other => other,
            })
            .map(|c| format!(" · {c}"))
            .unwrap_or_default();
        Some(format!("{w} × {h}{codec}"))
    }) {
        Some(text) => text,
        None => "–".to_string(),
    };
    let plays_colour = video
        .and_then(|v| v.hdr_type.clone())
        .unwrap_or_else(|| "–".to_string());
    let plays_fps = video
        .and_then(|v| v.frame_rate)
        .map(format_fps)
        .unwrap_or_else(|| "–".to_string());
    let selected_audio = if view.audio_tracks.is_empty() {
        None
    } else {
        Some(
            view.selected_audio
                .unwrap_or(0)
                .min(view.audio_tracks.len() - 1),
        )
    };
    let plays_sound = selected_audio
        .map(|i| {
            let track = &view.audio_tracks[i];
            let detail = audio_track_detail(track);
            if detail.is_empty() {
                audio_track_name(track, i)
            } else {
                detail
            }
        })
        .unwrap_or_else(|| "–".to_string());
    let bar_sound = selected_audio
        .map(|i| {
            let track = &view.audio_tracks[i];
            let codec = compact_audio_codec(track.codec.as_deref());
            let ch = channels_name(track.channels);
            match (codec.is_empty(), ch.is_empty()) {
                (false, false) => format!("{codec} {ch}"),
                (false, true) => codec.to_string(),
                (true, false) => ch.to_string(),
                (true, true) => "–".to_string(),
            }
        })
        .unwrap_or_else(|| "–".to_string());
    let bitrate_bps = view
        .instant_bitrate_bps
        .or(view.total_bitrate_bps)
        .or_else(|| video.and_then(|v| v.current_bitrate))
        .or_else(|| video.and_then(|v| v.content_bitrate));
    let plays_bitrate = match bitrate_bps {
        Some(bps) => format!("{:.1} Mb/s", bps as f64 / 1_000_000.0),
        None if view.session_elapsed_ms >= 5000 => "Not reported".to_string(),
        None => "–".to_string(),
    };

    let ahead_secs = match (view.buffered_end_ms, view.reported_ms) {
        (Some(end), Some(pos)) => Some(((end - pos).max(0) as f64 / 1000.0).round() as i64),
        (Some(end), None) => Some((end.max(0) as f64 / 1000.0).round() as i64),
        _ => None,
    };
    let long_ahead = |secs: i64| {
        if secs >= 120 {
            format!("{} min ahead", ((secs as f64) / 60.0).round() as i64)
        } else {
            format!("{secs} s ahead")
        }
    };
    let buffer_short = ahead_secs
        .map(long_ahead)
        .unwrap_or_else(|| "–".to_string());
    let buffer_long = ahead_secs
        .map(long_ahead)
        .unwrap_or_else(|| "–".to_string());
    let waits_short = format!("{}", view.buffering_count);
    let waits_long = if view.buffering_count == 0 {
        "0".to_string()
    } else if view.buffering_ms > 0 {
        format!(
            "{}, for {:.1} s",
            view.buffering_count,
            view.buffering_ms as f64 / 1000.0
        )
    } else {
        format!("{}", view.buffering_count)
    };

    let state = if view.starting {
        "Starting".to_string()
    } else if view.jumping {
        "Jumping".to_string()
    } else if view.loading {
        match view.buffer_percent {
            Some(pct) => format!("Loading {pct}%"),
            None => "Loading".to_string(),
        }
    } else if view.paused {
        "Paused".to_string()
    } else {
        "Playing".to_string()
    };
    let pos = view
        .reported_ms
        .unwrap_or(view.elapsed_ms.unwrap_or(0))
        .max(0);
    let position = match duration {
        Some(dur) => format!("{} of {}", fmt_clock(pos), fmt_clock(dur)),
        None => fmt_clock(pos),
    };
    let audio = match selected_audio {
        Some(i) => {
            let track = &view.audio_tracks[i];
            let lang = language_name(track.language.as_deref());
            if lang.is_empty() {
                format!("Track {} of {}", i + 1, view.audio_tracks.len())
            } else {
                format!("Track {} of {}, {}", i + 1, view.audio_tracks.len(), lang)
            }
        }
        None => "–".to_string(),
    };
    let subtitles = if view.subtitle_tracks.is_empty() {
        if view.subtitles_enabled {
            "On".to_string()
        } else {
            "Off".to_string()
        }
    } else if !view.subtitles_enabled {
        format!("Off, {} available", view.subtitle_tracks.len())
    } else {
        let chosen = view
            .selected_subtitle
            .and_then(|i| view.subtitle_tracks.get(i))
            .map(subtitle_track_name)
            .unwrap_or_else(|| "On".to_string());
        format!("{}, {} available", chosen, view.subtitle_tracks.len())
    };
    let mut link = view
        .link_host
        .filter(|h| !h.is_empty())
        .unwrap_or("–")
        .to_string();
    if let Some(format) = view.link_format.filter(|f| !f.is_empty()) {
        link.push_str("  ·  ");
        link.push_str(format);
    }
    let tv = if view.tv_release.trim().is_empty() {
        format!("Nuvio {}", env!("NUVIO_APP_VERSION"))
    } else {
        format!(
            "webOS {}  ·  Nuvio {}",
            view.tv_release.trim(),
            env!("NUVIO_APP_VERSION")
        )
    };

    let tv_colour = video.and_then(|v| v.hdr_type.as_deref());
    let src_colour = source.map(|s| source_colour(&s.hdr)).unwrap_or_default();
    let color_warn = matches!(src_colour.as_str(), "Dolby Vision" | "HDR10" | "HLG")
        && tv_colour.is_some_and(|tv| tv != src_colour);
    let tv_width = video.and_then(|v| v.width);
    let picture_warn = match says_picture.as_str() {
        "4K" => tv_width.is_some_and(|w| w < 3400),
        "1080p" => tv_width.is_some_and(|w| w < 1600),
        "720p" => tv_width.is_some_and(|w| w < 1100),
        _ => false,
    };

    StatsData {
        says_picture,
        says_colour,
        says_sound,
        says_size,
        says_bitrate,
        plays_picture,
        plays_colour,
        plays_fps,
        plays_sound,
        plays_bitrate,
        bar_sound,
        buffer_short,
        buffer_long,
        waits_short,
        waits_long,
        state,
        position,
        start_ms: view.start_latency_ms,
        last_jump_ms: view.last_jump_ms,
        audio,
        subtitles,
        link,
        tv,
        color_warn,
        picture_warn,
    }
}

#[cfg(feature = "wayland")]
fn draw_stats_bar(p: Painter, view: &crate::controls::ControlsView<'_>) {
    let data = compute_stats(view);
    player_glass(
        p,
        Rect::new(96.0, 36.0, 1728.0, 76.0),
        38.0,
        view.tint,
        view.hdr,
    );
    const Y: f32 = 75.0;
    const R: f32 = 1784.0;
    let items: [(f32, &str, &str, bool); 5] = [
        (136.0, "Picture", &data.plays_picture, data.picture_warn),
        (452.0, "Colour", &data.plays_colour, data.color_warn),
        (948.0, "Sound", &data.bar_sound, false),
        (1240.0, "Buffer", &data.buffer_short, false),
        (R, "Waits", &data.waits_short, false),
    ];
    for (x, label, value, warn) in items {
        let mut x = x;
        if (x - R).abs() < 0.5 {
            x -= text_width(label, 24, FACE_MED) + 12.0 + text_width(value, 26, FACE_BOLD);
        }
        text_vcenter(p, label, x, Y, 24, SAND, 0, FACE_MED);
        x += text_width(label, 24, FACE_MED) + 12.0;
        if warn {
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Alert,
                Rect::new(x, Y - 14.0, 28.0, 28.0),
                [0.945, 0.753, 0.369, 1.0],
            );
            x += 36.0;
        }
        text_vcenter(p, value, x, Y, 26, CREAM, 0, FACE_BOLD);
    }
}

#[cfg(feature = "wayland")]
#[allow(clippy::too_many_arguments)]
fn stats_cell(
    p: Painter,
    text: &str,
    x: f32,
    y: f32,
    width: f32,
    bold: bool,
    color: [f32; 4],
    warn: bool,
) {
    let mut x = x;
    let mut width = width;
    if warn {
        nuvio_ui::icons::draw(
            p,
            nuvio_ui::icons::Icon::Alert,
            Rect::new(x, y - 15.0, 28.0, 28.0),
            [0.945, 0.753, 0.369, 1.0],
        );
        x += 36.0;
        width -= 36.0;
    }
    let face = if bold { FACE_BOLD } else { FACE_MED };
    let text = ellipsis_to_fit(text, 24, face, width.max(20.0));
    text_vcenter(p, &text, x, y, 24, color, 0, face);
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
fn draw_stats_panel(p: Painter, view: &crate::controls::ControlsView<'_>) {
    const X: f32 = 96.0;
    const Y: f32 = 36.0;
    const W: f32 = 760.0;
    const H: f32 = 718.0;
    const STEP: f32 = 35.0;
    let data = compute_stats(view);
    player_glass(p, Rect::new(X, Y, W, H), 32.0, view.tint, view.hdr);
    let c1 = X + 32.0;
    let c2 = X + 184.0;
    let c3 = X + 408.0;
    let end = X + W - 32.0;
    let mut y = Y + 43.0;
    text_vcenter(p, "Stats", c1, y, 28, CREAM, 0, FACE_BOLD);
    stats_cell(p, "Source says", c2, y, 210.0, false, SAND, false);
    stats_cell(p, "TV is playing", c3, y, end - c3, true, SAND, false);
    y += STEP + 3.0;
    let compare: [(&str, &str, &str, bool, bool); 6] = [
        (
            "Picture",
            &data.says_picture,
            &data.plays_picture,
            data.picture_warn,
            false,
        ),
        (
            "Colour",
            &data.says_colour,
            &data.plays_colour,
            data.color_warn,
            false,
        ),
        ("Frame rate", "–", &data.plays_fps, false, false),
        ("Sound", &data.says_sound, &data.plays_sound, false, false),
        ("Size", &data.says_size, "", false, false),
        (
            "Bitrate",
            &data.says_bitrate,
            &data.plays_bitrate,
            false,
            true,
        ),
    ];
    for (label, says, plays, warn, plays_can_be_not_reported) in compare {
        stats_cell(p, label, c1, y, 148.0, false, SAND, false);
        let says_col = if says == "–" { SAND } else { CREAM };
        stats_cell(p, says, c2, y, 216.0, true, says_col, false);
        let playing_missing =
            plays == "–" || (plays_can_be_not_reported && plays == "Not reported");
        let plays_col = if playing_missing { SAND } else { CREAM };
        stats_cell(p, plays, c3, y, end - c3, true, plays_col, warn);
        y += STEP;
    }
    let rule = |p: Painter, y: f32| {
        p.rect(
            Rect::new(c1, y - 11.0, end - c1, 1.5),
            0.0,
            [1.0, 0.94, 0.86, 0.14],
            [1.0, 0.94, 0.86, 0.14],
            0.0,
        );
    };
    rule(p, y);
    y += 17.0;
    // Buffer graph: 40 bars, base at y+45-13? (graph sits between the Buffer and Waits rows).
    let gx = c3;
    let gw = end - c3;
    let gh = 58.0;
    let gy = y - 13.0;
    p.rect(
        Rect::new(gx, gy + gh, gw, 2.0),
        0.0,
        [1.0, 0.94, 0.86, 0.30],
        [1.0, 0.94, 0.86, 0.30],
        0.0,
    );
    for (i, &value) in view.buffer_graph.iter().enumerate() {
        let n = (gh * (value as f32).min(60.0) / 60.0).max(3.0);
        let bar_w = gw / 40.0 - 2.0;
        let col = if value < 3 {
            [0.945, 0.753, 0.369, 1.0]
        } else {
            with_alpha(CREAM, 0.62)
        };
        p.rect(
            Rect::new(gx + i as f32 * gw / 40.0, gy + gh - n, bar_w, n),
            1.0,
            col,
            col,
            0.0,
        );
    }
    stats_cell(p, "Buffer", c1, y, 148.0, false, SAND, false);
    stats_cell(p, &data.buffer_long, c2, y, 216.0, true, CREAM, false);
    y += STEP;
    stats_cell(p, "Waits", c1, y, 148.0, false, SAND, false);
    stats_cell(p, &data.waits_long, c2, y, 216.0, true, CREAM, false);
    y += STEP;
    rule(p, y);
    y += 17.0;
    let session: [(&str, String); 4] = [
        ("State", data.state.clone()),
        ("Position", data.position.clone()),
        (
            "Start",
            data.start_ms
                .map(format_secs1)
                .unwrap_or_else(|| "–".to_string()),
        ),
        (
            "Last jump",
            data.last_jump_ms
                .map(format_secs1)
                .unwrap_or_else(|| "–".to_string()),
        ),
    ];
    for (label, value) in session {
        stats_cell(p, label, c1, y, 148.0, false, SAND, false);
        stats_cell(p, &value, c2, y, end - c2, true, CREAM, false);
        y += STEP;
    }
    rule(p, y);
    y += 17.0;
    for (label, value) in [("Audio", &data.audio), ("Subtitles", &data.subtitles)] {
        stats_cell(p, label, c1, y, 148.0, false, SAND, false);
        stats_cell(p, value, c2, y, end - c2, true, CREAM, false);
        y += STEP;
    }
    rule(p, y);
    y += 17.0;
    stats_cell(p, "Link host", c1, y, 148.0, false, SAND, false);
    let link_width = end - c2;
    let link = trim_left_to_fit(&data.link, 24, FACE_BOLD, link_width);
    text_vcenter(p, &link, c2, y, 24, CREAM, 0, FACE_BOLD);
    y += STEP;
    stats_cell(p, "TV", c1, y, 148.0, false, SAND, false);
    stats_cell(p, &data.tv, c2, y, end - c2, true, CREAM, false);
}

/// Draw the v3 playback overlay and stats for one frame.
#[cfg(feature = "wayland")]
pub fn draw_controls(p: Painter, view: &crate::controls::ControlsView<'_>) {
    use crate::controls::{Mode, StatsMode};
    match view.mode {
        Mode::Hidden => {}
        Mode::Full => draw_player_sheet(p, view),
        Mode::Scrub => draw_player_scrub(p, view),
        Mode::Peek => draw_player_strip(p, view),
        Mode::Settled => draw_player_pill(p, view),
    }
    if view.mode == Mode::Full && view.picker.is_some() {
        draw_player_picker(p, view);
    }
    match view.stats {
        StatsMode::Off => {}
        StatsMode::Bar => draw_stats_bar(p, view),
        StatsMode::Full => draw_stats_panel(p, view),
    }
}

/// Launch splash: the app's own first frame is the same logo the system splash shows, drawn
/// from a small cropped texture (835x190, ~635 KB) plus one Fire disc, then the letters fade and
/// the lamp flies to the focused Home card ring. See docs/BRAND-TRANSITIONS.md.
static SPLASH_TEX: OnceLock<Option<u32>> = OnceLock::new();

fn splash_texture() -> Option<u32> {
    *SPLASH_TEX.get_or_init(|| {
        let bytes = std::fs::read(nuvio_base::paths::in_app_dir("splash.png")).ok()?;
        let (w, h, rgba) = nuvio_gfx::img::img_decode_owned(&bytes)?;
        let (cx, cy, cw, ch) = (543u32, 446u32, 835u32, 190u32);
        if w < cx + cw || h < cy + ch {
            return None;
        }
        let mut crop = Vec::with_capacity((cw * ch * 4) as usize);
        for y in 0..ch {
            let start = (((cy + y) * w + cx) * 4) as usize;
            crop.extend_from_slice(&rgba[start..start + (cw * 4) as usize]);
        }
        Some(upload_nearest(&crop, cw, ch))
    })
}

const SPLASH_LETTERS: [(f32, f32, f32, f32, u8); 7] = [
    (543.0, 446.0, 200.0, 104.0, 4),
    (543.0, 550.0, 58.0, 86.0, 4),
    (685.0, 550.0, 58.0, 86.0, 4),
    (771.0, 446.0, 161.0, 190.0, 3),
    (952.0, 446.0, 158.0, 190.0, 2),
    (1131.0, 446.0, 47.0, 190.0, 1),
    (1205.0, 446.0, 173.0, 190.0, 0),
];

fn draw_splash_letters(p: Painter, tex: Option<u32>, alpha_for: impl Fn(u8) -> f32) {
    let Some(tex) = tex else {
        return;
    };
    let (cx, cy, cw, ch) = (543.0f32, 446.0f32, 835.0f32, 190.0f32);
    for &(x, y, w, h, stage) in &SPLASH_LETTERS {
        let a = alpha_for(stage).clamp(0.0, 1.0);
        if a <= 0.004 {
            continue;
        }
        // draw_tex_uv takes (offset.xy, scale.zw), not (u0, v0, u1, v1).
        let uv = [(x - cx) / cw, (y - cy) / ch, w / cw, h / ch];
        p.tex_uv(tex, uv, Rect::new(x, y, w, h), 0.0, [1.0, 1.0, 1.0, a]);
    }
}

fn draw_splash_hold(p: Painter) {
    p.rect(
        Rect::new(0.0, 0.0, W, H),
        0.0,
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0, 1.0],
        0.0,
    );
    draw_splash_letters(p, splash_texture(), |_| 1.0);
    p.rect(
        Rect::new(603.0, 552.0, 80.0, 80.0),
        40.0,
        fire(),
        fire(),
        0.0,
    );
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rect::new(l(a.x, b.x), l(a.y, b.y), l(a.w, b.w), l(a.h, b.h))
}

fn draw_splash_release(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    now: u32,
    elapsed: u32,
    has_content: bool,
) {
    p.rect(
        Rect::new(0.0, 0.0, W, H),
        0.0,
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0, 1.0],
        0.0,
    );
    // Home lights up after the lamp has left the logo.
    if elapsed >= 240 {
        let t = ((elapsed - 240) as f32 / 300.0).clamp(0.0, 1.0);
        let la = crate::motion::out_cubic(t);
        if la > 0.004 {
            draw_page(p.alpha(la), shared, state, now);
        }
    }
    // Letters fade furthest from the lamp first (o, i, v, u, n).
    draw_splash_letters(p, splash_texture(), |stage| {
        let offset = u32::from(stage) * 30;
        if elapsed <= offset {
            1.0
        } else {
            1.0 - crate::motion::out_cubic((elapsed - offset) as f32 / 110.0)
        }
    });
    // The lamp.
    if !has_content {
        let a = if elapsed < 120 {
            1.0
        } else {
            1.0 - crate::motion::out_cubic((elapsed - 120) as f32 / 110.0)
        };
        if a > 0.004 {
            p.rect(
                Rect::new(603.0, 552.0, 80.0, 80.0),
                40.0,
                [fire()[0], fire()[1], fire()[2], a],
                [fire()[0], fire()[1], fire()[2], a],
                0.0,
            );
        }
        return;
    }
    if elapsed < 120 {
        p.rect(
            Rect::new(603.0, 552.0, 80.0, 80.0),
            40.0,
            fire(),
            fire(),
            0.0,
        );
        return;
    }
    let fly = crate::motion::in_out_cubic(((elapsed - 120) as f32 / 360.0).clamp(0.0, 1.0));
    let from = Rect::new(603.0, 552.0, 80.0, 80.0);
    let to = Rect::new(96.0, 672.0, 720.0, 324.0);
    let rect = lerp_rect(from, to, fly);
    let radius = 40.0 + (28.0 - 40.0) * fly;
    let fill = (1.0 - ((elapsed - 120) as f32 / 200.0)).clamp(0.0, 1.0);
    if fill > 0.004 {
        p.rect(
            rect,
            radius,
            [fire()[0], fire()[1], fire()[2], fill],
            [fire()[0], fire()[1], fire()[2], fill],
            0.0,
        );
    }
    if elapsed >= 120 {
        let ring = if elapsed > 480 {
            1.0 - crate::motion::out_cubic((elapsed - 480) as f32 / 110.0)
        } else {
            1.0
        };
        if ring > 0.004 {
            p.rring(rect, radius, 4.0, [fire()[0], fire()[1], fire()[2], ring]);
        }
    }
}

pub fn draw(p: Painter, shared: &Shared, state: &mut State, now: u32) {
    state.now_ms = now;
    if !state.splash_done {
        if splash_texture().is_none() {
            state.splash_done = true;
        } else {
            if state.splash_start.is_none() {
                state.splash_start = Some(now);
            }
            let start = state.splash_start.unwrap_or(now);
            if state.splash_release.is_none() {
                state.upload_pending();
                let (ready, error) = {
                    let model = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let items = row_items(&model, state.row);
                    let ready = items
                        .first()
                        .is_some_and(|item| state.plates.contains_key(&item.id));
                    (ready, model.home.error.is_some())
                };
                if ready || error || now.wrapping_sub(start) >= 1500 {
                    state.splash_release = Some(now);
                }
            }
            if let Some(released) = state.splash_release {
                let elapsed = now.wrapping_sub(released);
                if elapsed >= 600 {
                    state.splash_done = true;
                    crate::profile::mark("home: splash done");
                } else {
                    let has_content = {
                        let model = shared
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        !model.home.items.is_empty()
                            || !model.home.series.is_empty()
                            || !model.history_items.is_empty()
                    };
                    draw_splash_release(p, shared, state, now, elapsed, has_content);
                    return;
                }
            } else {
                draw_splash_hold(p);
                return;
            }
        }
    }
    draw_page(p, shared, state, now);
}

fn draw_page(p: Painter, shared: &Shared, state: &mut State, now: u32) {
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
    top_bar(p, 0, state.bar_focus);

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
            let focus = state.row_focus[state.row.min(2)].min(items.len().saturating_sub(1));
            let mut out = Vec::new();
            if let Some(item) = items.get(focus) {
                if !state.plates.contains_key(&item.id) {
                    out.push(item.clone());
                }
                for item in items.iter().skip(focus + 1).take(5) {
                    if !state.plates.contains_key(&item.id) {
                        out.push(item.clone());
                    }
                }
            }
            out
        };
        if !missing.is_empty() {
            queue_posters(shared.clone(), missing);
        }
    }

    // Row title (centred vertically on the baseline position).
    text_vcenter(p, &view.row_label, 96.0, 646.0, 32, CREAM, 0, FACE_BOLD);

    // Open card (fixed left slot). Poster is flush at 216x324; the single focus ring wraps the
    // whole card.
    let bar_active = state.bar_focus.is_some();
    let card = Rect::new(96.0, 672.0, 720.0, 324.0);
    glass(
        p,
        card,
        28.0,
        true,
        Some(if bar_active { CREAM } else { fire() }),
    );

    // Focused poster: flush left, full colour, no inner ring.
    let poster = Rect::new(96.0, 672.0, 216.0, 324.0);
    let focused_poster = focused_id(shared, state);
    if let Some((full, _)) = state.touch_plate(&focused_poster) {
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
    if bar_active {
        p.rring(card, 28.0, 3.2, with_alpha(CREAM, 0.86));
    } else {
        p.rring(card, 28.0, 4.0, fire());
    }

    // Card typography, vertically centred on the card's rhythm; every line is fitted to the
    // poster-to-card-edge text column (340..788).
    let tx = MARGIN + 244.0;
    let max_text_w = 448.0;
    let (title, size) = fit_title(&view.title, 38, FACE_BOLD, max_text_w);
    text_vcenter(p, &title, tx, 712.0, size, CREAM, 0, FACE_BOLD);
    let meta = ellipsis_to_fit(&view.meta, 24, FACE_MED, max_text_w);
    text_vcenter(p, &meta, tx, 754.0, 24, SAND, 0, FACE_MED);
    let syn_lines = wrap_lines(&view.synopsis, 24, FACE_MED, max_text_w, 3);
    for (i, line) in syn_lines.iter().enumerate() {
        text_vcenter(p, line, tx, 792.0 + i as f32 * 30.0, 24, SAND, 0, FACE_MED);
    }
    if !view.ends.is_empty() {
        text_vcenter(p, &view.ends, tx, 956.0, 26, CREAM, 0, FACE_BOLD);
    }

    // Resting posters: items after the focused one, in their own row right of the card.
    let items = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        row_items(&model, state.row).to_vec()
    };
    let focus = state.row_focus[state.row.min(2)].min(items.len().saturating_sub(1));
    let mut rank = 0usize;
    for (i, item) in items.iter().enumerate() {
        if i <= focus {
            continue;
        }
        let x = 852.0 + rank as f32 * 252.0;
        if x >= W {
            break;
        }
        let rect = Rect::new(x, 672.0, 216.0, 324.0);
        if let Some((_, rest)) = state.touch_plate(&item.id) {
            p.tex(rest, rect, 24.0, [1.0, 1.0, 1.0, 1.0]);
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
            let initial: String = item
                .name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            text_vcenter(p, &initial, x + 108.0, 858.0, 64, DUST, 1, FACE_BOLD);
        }
        rank += 1;
    }

    // Next row's name at the foot of the ground.
    if let Some(hint) = view.hint.as_deref() {
        text_vcenter(p, hint, MARGIN, 1040.0, 28, SAND, 0, FACE_MED);
    }
}

/// Lamplight Search: glass query field, live Cinemeta results with an open card, and the D-pad
/// letter grid (the only keyboard — the television uses it with the remote too).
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

    // Query field.
    let field = Rect::new(MARGIN, 140.0, CONTENT_W, 84.0);
    glass(p, field, 42.0, true, None);
    let ring = if text_mode {
        (2.6, FIRE_DEFAULT)
    } else if focus.is_some() {
        (1.6, with_alpha(CREAM, 0.35))
    } else {
        (1.6, with_alpha(CREAM, 0.14))
    };
    p.rring(field, 42.0, ring.0, ring.1);
    let qx = MARGIN + 44.0;
    if query.is_empty() {
        text_vcenter(
            p,
            "Search movies and series",
            qx,
            182.0,
            40,
            with_alpha(SAND, 0.55),
            0,
            FACE_MED,
        );
    } else {
        let shown = ellipsis_to_fit(&query, 42, FACE_BOLD, 1320.0);
        let shown_w = text_width(&shown, 42, FACE_BOLD);
        text_vcenter(p, &shown, qx, 182.0, 42, CREAM, 0, FACE_BOLD);
        let caret_x = qx + shown_w;
        p.rect(
            Rect::new(caret_x + 6.0, 160.0, 3.0, 44.0),
            1.5,
            fire(),
            fire(),
            0.0,
        );
    }
    if loading {
        text_vcenter(
            p,
            "Searching…",
            CONTENT_RIGHT - 44.0,
            182.0,
            26,
            SAND,
            2,
            FACE_MED,
        );
    } else if !results.is_empty() {
        let count = format!(
            "{} result{}",
            results.len(),
            if results.len() == 1 { "" } else { "s" }
        );
        text_vcenter(
            p,
            &count,
            CONTENT_RIGHT - 44.0,
            182.0,
            26,
            SAND,
            2,
            FACE_MED,
        );
    }

    if let Some(err) = error.as_deref() {
        if results.is_empty() && !loading {
            let line = ellipsis_to_fit(err, 32, FACE_MED, CONTENT_W);
            text_vcenter(p, &line, MARGIN, 360.0, 32, SAND, 0, FACE_MED);
        }
    } else if results.is_empty() && !loading {
        let hint = if query.is_empty() {
            "Start typing to search movies and series."
        } else {
            "No titles matched that search."
        };
        text_vcenter(p, hint, MARGIN, 360.0, 32, SAND, 0, FACE_MED);
    }

    // Results: an open card for the focused result (or the first result while typing), then
    // resting posters for the remaining results.
    if !results.is_empty() {
        let result_mode = state.search_result.is_some();
        let selected = state
            .search_result
            .or(state.search_kept)
            .unwrap_or(0)
            .min(results.len().saturating_sub(1));
        {
            let mut visible = vec![selected];
            for offset in 1..results.len().min(6) {
                visible.push((selected + offset) % results.len());
            }
            let missing: Vec<MetaPreview> = visible
                .into_iter()
                .filter_map(|idx| results.get(idx))
                .filter(|item| !state.plates.contains_key(&item.id))
                .cloned()
                .collect();
            if !missing.is_empty() {
                queue_posters(shared.clone(), missing);
            }
        }
        if let Some(item) = results.get(selected) {
            // One open card shared with Home: 720 wide, 216x324 poster flush left, text at +244.
            let card = Rect::new(MARGIN, 250.0, 720.0, 324.0);
            glass(
                p,
                card,
                28.0,
                true,
                Some(if result_mode { fire() } else { CREAM }),
            );
            let poster = Rect::new(MARGIN, 250.0, 216.0, 324.0);
            if let Some((full, _)) = state.touch_plate(&item.id) {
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
            p.rring(
                card,
                28.0,
                4.0,
                if result_mode {
                    fire()
                } else {
                    with_alpha(CREAM, 0.92)
                },
            );
            let tx = MARGIN + 244.0;
            let max_w = 448.0;
            let (title, size) = fit_title(&item.name, 34, FACE_BOLD, max_w);
            text_vcenter(p, &title, tx, 290.0, size, CREAM, 0, FACE_BOLD);
            let year = item
                .release_info
                .as_deref()
                .or(item.released.as_deref())
                .filter(|v| !v.is_empty())
                .unwrap_or("");
            let mut facts = Vec::new();
            if !year.is_empty() {
                facts.push(year.chars().take(4).collect::<String>());
            }
            facts.push(
                if item.kind == "series" {
                    "Series"
                } else {
                    "Movie"
                }
                .to_string(),
            );
            if let Some(rating) = item.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
                facts.push(format!("★ {rating}"));
            }
            let facts_line = ellipsis_to_fit(&facts.join("  ·  "), 24, FACE_MED, max_w);
            text_vcenter(p, &facts_line, tx, 330.0, 24, SAND, 0, FACE_MED);
            let syn = item
                .description
                .clone()
                .filter(|text| !text.is_empty())
                .or_else(|| {
                    let model = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    model.search_synopses.get(&item.id).cloned()
                });
            let syn = match syn {
                Some(text) => text,
                None => {
                    torbox_ui::request_synopsis(shared, &item.kind, &item.id);
                    String::new()
                }
            };
            let lines = wrap_lines(&syn, 23, FACE_MED, max_w, 3);
            for (i, line) in lines.iter().enumerate() {
                text_vcenter(p, line, tx, 368.0 + i as f32 * 30.0, 23, SAND, 0, FACE_MED);
            }
            let open_hint = if result_mode {
                "OK opens  ·  Down back to keys"
            } else if text_mode {
                "Down chooses results"
            } else {
                "Up chooses results"
            };
            text_vcenter(p, open_hint, tx, 542.0, 24, SAND, 0, FACE_MED);

            // Other results scroll with the selection: the posters after the open card slide in.
            let total = results.len();
            let mut rank = 0usize;
            if total > 1 {
                for offset in 1..total {
                    if rank >= 6 {
                        break;
                    }
                    let idx = (selected + offset) % total;
                    let other = &results[idx];
                    let x = MARGIN + 720.0 + 36.0 + rank as f32 * 252.0;
                    if x >= W {
                        break;
                    }
                    let rect = Rect::new(x, 250.0, 216.0, 324.0);
                    if let Some((_, rest)) = state.touch_plate(&other.id) {
                        p.tex(rest, rect, 24.0, [1.0, 1.0, 1.0, 1.0]);
                        p.rring(rect, 24.0, 1.2, with_alpha(CREAM, 0.10));
                    } else {
                        p.rect(
                            rect,
                            24.0,
                            with_alpha(ink(0), 0.92),
                            with_alpha(ink(0), 0.92),
                            0.0,
                        );
                        let initial: String = other
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_default();
                        text_vcenter(p, &initial, x + 108.0, 412.0, 64, DUST, 1, FACE_BOLD);
                    }
                    rank += 1;
                }
            }
        }
    }

    let sheet = Rect::new(MARGIN, 592.0, CONTENT_W, 446.0);
    glass(p, sheet, 32.0, false, None);
    p.rring(sheet, 32.0, 1.4, with_alpha(CREAM, 0.16));
    let key_focus = if state.search_result.is_some() || text_mode {
        None
    } else {
        focus
    };
    const TILE_W: f32 = 128.0;
    const TILE_H: f32 = 72.0;
    const GAP_X: f32 = 12.0;
    const PITCH_Y: f32 = 86.0;
    const GRID_Y0: f32 = 646.0;
    const GRID_COLS: f32 = 10.0;
    // All four rows share the ten-column grid's left edge so the keys line up in columns.
    let row_w = GRID_COLS * TILE_W + (GRID_COLS - 1.0) * GAP_X;
    let x0 = MARGIN + (CONTENT_W - row_w) * 0.5;
    for (i, label) in torbox_ui::SEARCH_TILES.iter().enumerate() {
        let (row, col) = torbox_ui::search_tile_pos(i);
        let wide = *label == "Space";
        let r = Rect::new(
            x0 + col as f32 * (TILE_W + GAP_X),
            GRID_Y0 + row as f32 * PITCH_Y,
            if wide { TILE_W * 2.0 + GAP_X } else { TILE_W },
            TILE_H,
        );
        let focused = key_focus == Some(i as u32);
        if focused {
            p.rect(r, 20.0, FIRE_DEFAULT, FIRE_DEFAULT, 0.0);
            p.rring(r, 20.0, 2.0, with_alpha(CREAM, 0.30));
        } else {
            p.rect(
                r,
                20.0,
                [1.0, 0.94, 0.86, 0.075],
                [1.0, 0.94, 0.86, 0.055],
                0.0,
            );
            p.rring(r, 20.0, 1.2, with_alpha(CREAM, 0.12));
        }
        let single = label.chars().count() == 1;
        let size = if single { 34 } else { 25 };
        text_vcenter(
            p,
            label,
            r.x + r.w * 0.5,
            r.y + r.h * 0.5,
            size,
            if focused { INK } else { SAND },
            1,
            FACE_BOLD,
        );
    }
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
fn sheet_glass(p: Painter, r: Rect, radius: f32) {
    let shadow = Rect::new(r.x + 2.0, r.y + 10.0, r.w - 4.0, r.h);
    p.rect(
        shadow,
        radius,
        [0.01, 0.004, 0.012, 0.34],
        [0.01, 0.004, 0.012, 0.46],
        0.0,
    );
    let t = tint();
    let top = [
        0.22 * 0.80 + t[0] * 0.20 * 0.62,
        0.14 * 0.80 + t[1] * 0.20 * 0.62,
        0.19 * 0.80 + t[2] * 0.20 * 0.62,
        0.80,
    ];
    let bot = [
        0.11 * 0.84 + t[0] * 0.16 * 0.5,
        0.065 * 0.84 + t[1] * 0.16 * 0.5,
        0.12 * 0.84 + t[2] * 0.16 * 0.5,
        0.88,
    ];
    p.rect_rimmed_w(r, radius, top, bot, [1.0, 0.94, 0.86, 0.40], 1.5, 1.7);
    let lift = Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h * 0.45);
    p.rect(
        lift,
        (radius - 2.0).max(2.0),
        [1.0, 0.94, 0.86, 0.07],
        [1.0, 0.94, 0.86, 0.0],
        0.0,
    );
}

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

fn draw_title_logo_or_text(p: Painter, state: &mut State, shared: &Shared, meta: &Meta, now: u32) {
    // Logo pinned bottom-left of the hero field: x=136, bottom=438.
    let logo = state.touch_logo(&meta.id);
    if let Some((tex, w, h)) = logo {
        let r = Rect::new(136.0, 438.0 - h as f32, w as f32, h as f32);
        p.tex(tex, r, 0.0, [1.0, 1.0, 1.0, 1.0]);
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
    let _ = shared;
    // Typed title fallback: shrink 68..48 over at most 720 px; then wrap up to 3 lines at 48.
    let (one, size) = fit_title(&meta.name, 68, FACE_BOLD, 720.0);
    if size >= 50 || text_width(&meta.name, size, FACE_BOLD) <= 720.0 {
        text_vcenter(p, &one, 136.0, 412.0, size, CREAM, 0, FACE_BOLD);
        return;
    }
    let lines = wrap_lines(&meta.name, 48, FACE_BOLD, 720.0, 3);
    let total = lines.len();
    for (i, line) in lines.iter().enumerate() {
        let cy = 412.0 - (total.saturating_sub(1) as f32) * 56.0 * 0.5 + i as f32 * 56.0;
        text_vcenter(p, line, 136.0, cy, 48, CREAM, 0, FACE_BOLD);
    }
}

fn draw_facts_line(p: Painter, meta: &Meta, is_series: bool) {
    let mut x = 136.0;
    if let Some(rating) = meta.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
        let star = format!("★ {rating}");
        text_vcenter(p, &star, x, 478.0, 28, CREAM, 0, FACE_BOLD);
        x += text_width(&star, 28, FACE_BOLD) + 18.0;
    }
    let mut parts = Vec::new();
    let year = meta
        .released
        .as_deref()
        .or(meta.release_info.as_deref())
        .and_then(|v| {
            let y: String = v.chars().take(4).collect();
            (y.len() == 4 && y.chars().all(|c| c.is_ascii_digit())).then_some(y)
        });
    if let Some(year) = year {
        parts.push(year);
    }
    if is_series {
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
    } else if let Some(mins) = meta.runtime.as_deref().and_then(parse_runtime_minutes) {
        parts.push(runtime_label(mins));
    }
    if !parts.is_empty() {
        let rest = parts.join("  ·  ");
        text_vcenter(p, &rest, x, 478.0, 28, SAND, 0, FACE_MED);
    }
}

#[allow(clippy::too_many_arguments)]
fn source_list_area(
    p: Painter,
    state: &mut State,
    meta_id: &str,
    rows: &[torbox_ui::SourceRow],
    stream_loading: bool,
    problem: Option<torbox_ui::StreamProblem>,
    focused: bool,
    focus_index: usize,
    picked: usize,
    episode_note: Option<&str>,
) {
    let _ = state;
    text_vcenter(p, "Sources", 1104.0, 570.0, 32, CREAM, 0, FACE_BOLD);
    let count_text = if rows.is_empty() {
        String::new()
    } else if focused {
        format!("{} of {}", focus_index + 1, rows.len())
    } else {
        format!("{} found", rows.len())
    };
    if !count_text.is_empty() {
        text_vcenter(p, &count_text, 1784.0, 570.0, 26, SAND, 2, FACE_MED);
    }
    if rows.is_empty() {
        if stream_loading {
            // Five subtle blank rows; first carries "Finding sources".
            for slot in 0..5usize {
                let r = Rect::new(1104.0, 604.0 + slot as f32 * 83.0, 680.0, 74.0);
                let a = if slot == 0 { 0.055 } else { 0.035 };
                p.rect_rimmed_w(
                    r,
                    22.0,
                    [1.0, 0.94, 0.86, a],
                    [1.0, 0.94, 0.86, a * 0.6],
                    with_alpha(CREAM, 0.08),
                    1.0,
                    1.0,
                );
            }
            let note = match episode_note {
                Some(label) if !label.is_empty() => format!("Finding sources · {label}"),
                _ => "Finding sources".to_owned(),
            };
            text_vcenter(p, &note, 1136.0, 641.0, 28, SAND, 0, FACE_MED);
            return;
        }
        if let Some(problem) = problem {
            // Alert mark and message.
            let cy = 648.0;
            p.rect(
                Rect::new(1104.0, cy - 18.0, 36.0, 36.0),
                18.0,
                [1.0, 0.667, 0.298, 0.22],
                [1.0, 0.667, 0.298, 0.22],
                0.0,
            );
            text_vcenter(p, "!", 1122.0, cy, 26, fire(), 1, FACE_BOLD);
            let message = problem.message();
            text_vcenter(p, message, 1156.0, cy - 16.0, 28, CREAM, 0, FACE_BOLD);
            text_vcenter(p, problem.hint(), 1156.0, cy + 22.0, 24, SAND, 0, FACE_MED);
            return;
        }
        text_vcenter(p, "No sources yet", 1104.0, 648.0, 28, CREAM, 0, FACE_BOLD);
        text_vcenter(
            p,
            "Press Play to search for streams",
            1104.0,
            684.0,
            24,
            SAND,
            0,
            FACE_MED,
        );
        return;
    }
    let len = rows.len();
    let start = focus_index.saturating_sub(2).min(len.saturating_sub(5));
    for slot in 0..5usize {
        let idx = start + slot;
        let Some(row) = rows.get(idx) else {
            break;
        };
        let r = Rect::new(1104.0, 604.0 + slot as f32 * 83.0, 680.0, 74.0);
        let is_focus = focused && idx == focus_index;
        let is_pick = idx == picked;
        if is_focus {
            p.rect(r, 22.0, fire(), fire(), 0.0);
        } else {
            p.rect_rimmed_w(
                r,
                22.0,
                [1.0, 0.94, 0.86, 0.085],
                [1.0, 0.94, 0.86, 0.05],
                with_alpha(CREAM, 0.12),
                1.1,
                1.1,
            );
        }
        let main = if is_focus { INK } else { CREAM };
        let rest = if is_focus { INK } else { SAND };
        // Mark column: tick disc when Play uses this row; play glyph when focused.
        if is_focus {
            text_vcenter(p, "▶", 1138.0, r.y + 37.0, 22, INK, 1, FACE_BOLD);
        } else if is_pick {
            p.rect(
                Rect::new(1124.0, r.y + 23.0, 28.0, 28.0),
                14.0,
                CREAM,
                CREAM,
                0.0,
            );
            text_vcenter(p, "✓", 1138.0, r.y + 37.0, 22, INK, 1, FACE_BOLD);
        }
        let picture = ellipsis_to_fit(&row.picture, 28, FACE_BOLD, 500.0);
        text_vcenter(p, &picture, 1172.0, r.y + 27.0, 28, main, 0, FACE_BOLD);
        let detail = ellipsis_to_fit(&row.detail, 24, FACE_MED, 540.0);
        text_vcenter(p, &detail, 1172.0, r.y + 55.0, 24, rest, 0, FACE_MED);
        if !row.size.is_empty() {
            text_vcenter(p, &row.size, 1760.0, r.y + 27.0, 28, main, 2, FACE_BOLD);
        }
        if idx == 0 {
            text_vcenter(p, "Best match", 1760.0, r.y + 55.0, 24, rest, 2, FACE_BOLD);
        }
    }
    // 6px position bar right of the list.
    if len > 5 {
        let track = Rect::new(1800.0, 604.0, 6.0, 402.0);
        p.rect(
            track,
            3.0,
            with_alpha(CREAM, 0.14),
            with_alpha(CREAM, 0.14),
            0.0,
        );
        let frac = len as f32;
        let thumb_h = (402.0 * 5.0 / frac).max(30.0);
        let thumb_y = 604.0 + (402.0 - thumb_h) * (start as f32 / (len - 5).max(1) as f32);
        p.rect(
            Rect::new(1800.0, thumb_y, 6.0, thumb_h),
            3.0,
            with_alpha(CREAM, 0.68),
            with_alpha(CREAM, 0.68),
            0.0,
        );
    }
    let _ = meta_id;
}

/// Lamplight Detail redesign: official title logo over the backdrop, facts line and a glass sheet
/// that acts on the title. Movies show story/credits left and sources right; series show season
/// tabs and a five-episode rail, opening the source list as a second sheet state.
pub fn draw_detail(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    active: usize,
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
        )
    };
    let Some(meta) = meta_arc else {
        let msg = if loading {
            "Loading title…".to_string()
        } else if let Some(err) = error {
            err
        } else {
            "Nothing to show".to_string()
        };
        paint_canvas(p);
        text_vcenter(p, &msg, W * 0.5, 360.0, 36, SAND, 1, FACE_MED);
        top_bar(p, active, bar_focus);
        return;
    };
    let detail_changed = state.ensure_detail(&kind, &meta.id);
    if detail_changed || !state.plates.contains_key(&meta.id) || !state.skies.contains_key(&meta.id)
    {
        queue_detail_art(shared, &meta);
    }
    // Sync the rail to the episode the model opened on (preferred from history).
    if state.detail_video_id.is_none() {
        if let Some(id) = stream_video_id.as_deref() {
            state.locate_video(&meta, &seasons, id);
        }
    }
    let is_series = kind == "series" || meta.kind == "series";

    // Backdrop + dissolve + ground carry + top bar.
    paint_canvas(p);
    if let Some(tex) = state.touch_sky(&meta.id) {
        p.tex_uv(
            tex,
            [0.0, 0.040, 1.0, 0.5585],
            Rect::new(0.0, 0.0, W, 560.0),
            0.0,
            [1.0, 1.0, 1.0, 1.0],
        );
        if state.dissolve != 0 {
            p.tex(
                state.dissolve,
                Rect::new(0.0, 442.0, W, 120.0),
                0.0,
                [1.0, 1.0, 1.0, 1.0],
            );
        }
    }
    let ground = [0.075, 0.042, 0.082];
    p.rect(
        Rect::new(0.0, 560.0, W, 320.0),
        0.0,
        [ground[0], ground[1], ground[2], 1.0],
        [ground[0], ground[1], ground[2], 0.0],
        0.0,
    );
    top_bar(p, active, bar_focus);

    // Title corner gradient behind the logo/facts for readability.
    p.rect(
        Rect::new(0.0, 170.0, 1180.0, 390.0),
        0.0,
        [ground[0], ground[1], ground[2], 0.0],
        [ground[0], ground[1], ground[2], 0.0],
        0.0,
    );
    draw_title_logo_or_text(p, state, shared, &meta, state.now_ms);
    draw_facts_line(p, &meta, is_series);

    // Sheet.
    let sheet = Rect::new(96.0, 524.0, 1728.0, 508.0);
    sheet_glass(p, sheet, 32.0);

    let shown_video = if is_series {
        state
            .selected_video_index(&meta, &seasons)
            .and_then(|idx| meta.videos.get(idx))
            .or_else(|| meta.videos.first())
    } else {
        None
    };
    let selected_season = seasons.get(state.detail_season);
    let selected_len = selected_season.map(|s| s.episodes.len()).unwrap_or(0);
    let selected_episode_pos = state.detail_episode.min(selected_len.saturating_sub(1));
    let focus_episode = state.detail_zone == DetailZone::Episodes;
    let seasons_zone = state.detail_zone == DetailZone::Seasons;

    if is_series {
        if let Some(season) = selected_season {
            let win = selected_len.saturating_sub(5);
            let start = selected_episode_pos.saturating_sub(2).min(win);
            // Queue the visible five stills + next two (wrapping to before if at the end).
            let mut jobs: Vec<(String, String)> = Vec::new();
            for offset in 0..7usize {
                let pos = if start + offset < selected_len {
                    start + offset
                } else if selected_len > 7 && start + offset >= selected_len {
                    start + offset - selected_len
                } else {
                    continue;
                };
                if let Some(&v_idx) = season.episodes.get(pos) {
                    if let Some(video) = meta.videos.get(v_idx) {
                        if let Some(url) = video.thumbnail.as_deref().filter(|u| !u.is_empty()) {
                            jobs.push((video.id.clone(), url.to_owned()));
                        }
                    }
                }
            }
            if !jobs.is_empty() {
                queue_stills(shared, jobs);
            }
        }
    }

    // ---- Sheet content ----
    if is_series {
        let sources_open = state.detail_sources_open;
        if sources_open {
            // Left column: the Play episode's summary; right column: same source list.
            let show_video = stream_video_id
                .as_deref()
                .and_then(|id| meta.videos.iter().find(|v| v.id == id));
            let label = stream_title
                .clone()
                .or_else(|| show_video.map(torbox_ui::episode_short_label))
                .unwrap_or_default();
            let title = show_video
                .and_then(|v| v.display_title())
                .map(str::to_owned)
                .unwrap_or_else(|| "Episode".to_owned());
            let heading = ellipsis_to_fit(&format!("{label} · {title}"), 32, FACE_BOLD, 880.0);
            text_vcenter(p, &heading, 136.0, 572.0, 32, CREAM, 0, FACE_BOLD);
            let mut sub = Vec::new();
            if let Some(v) = show_video {
                if let Some(date) = show_episode_date(&meta, v) {
                    if let Some(formatted) = month_day_year(date) {
                        sub.push(formatted);
                    }
                }
            }
            let len = episode_runtime_label(&meta);
            if !len.is_empty() {
                sub.push(len);
            }
            let still_x = 136.0f32;
            let still_y = 622.0f32;
            if let Some(v) = show_video {
                let r = Rect::new(still_x, still_y, 312.0, 176.0);
                if let Some(tex) = state.touch_still(&v.id) {
                    p.tex(tex, r, 18.0, [1.0, 1.0, 1.0, 1.0]);
                } else {
                    p.rect(
                        r,
                        18.0,
                        [1.0, 0.94, 0.86, 0.075],
                        [1.0, 0.94, 0.86, 0.055],
                        0.0,
                    );
                    p.rring(r, 18.0, 1.2, with_alpha(CREAM, 0.14));
                    let num = format!("{}", v.episode.unwrap_or(1));
                    text_vcenter(
                        p,
                        &num,
                        still_x + 156.0,
                        still_y + 88.0,
                        64,
                        with_alpha(CREAM, 0.34),
                        1,
                        FACE_BOLD,
                    );
                }
                if let Some(progress) = crate::history::episode_progress(&meta.id, &v.id) {
                    if !progress.finished && progress.position_ms >= 15_000 {
                        let frac = progress
                            .duration_ms
                            .filter(|d| *d > 0)
                            .map(|d| (progress.position_ms as f32 / d as f32).clamp(0.0, 1.0))
                            .unwrap_or(0.0);
                        let bar = Rect::new(still_x + 16.0, still_y + 158.0, 280.0, 6.0);
                        p.rect(
                            bar,
                            3.0,
                            with_alpha(CREAM, 0.30),
                            with_alpha(CREAM, 0.30),
                            0.0,
                        );
                        if frac > 0.01 {
                            p.rect(
                                Rect::new(bar.x, bar.y, (bar.w * frac).max(6.0), 6.0),
                                3.0,
                                CREAM,
                                CREAM,
                                0.0,
                            );
                        }
                    }
                }
            }
            let text_x = 482.0f32;
            let text_w = 580.0f32;
            let mut y = still_y + 10.0;
            if !sub.is_empty() {
                let line = ellipsis_to_fit(&sub.join(" · "), 26, FACE_MED, text_w);
                text_vcenter(p, &line, text_x, y, 26, SAND, 0, FACE_MED);
                y += 38.0;
            }
            let overview = show_video.and_then(|v| v.overview.as_deref()).unwrap_or("");
            let lines = wrap_lines(overview, 26, FACE_MED, text_w, 5);
            for (i, line) in lines.iter().enumerate() {
                text_vcenter(p, line, text_x, y + i as f32 * 35.0, 26, SAND, 0, FACE_MED);
            }
            source_list_area(
                p,
                state,
                &meta.id,
                &rows,
                stream_loading,
                problem,
                state.detail_zone == DetailZone::Sources,
                state.detail_source,
                picked,
                stream_title.as_deref(),
            );
        } else {
            // Season tabs.
            let multi = seasons.len() > 1;
            if let Some(season) = selected_season {
                if multi {
                    // Fit as many tabs around the selected one as fit before x=1420.
                    let mut widths: Vec<f32> = seasons
                        .iter()
                        .map(|s| {
                            let w = text_width(&s.label, 28, FACE_MED) + 40.0;
                            w.max(64.0)
                        })
                        .collect();
                    let gap = 8.0;
                    let max_right = 1420.0;
                    let mut left = state.detail_season;
                    let mut right = state.detail_season + 1;
                    let mut used = 0.0;
                    let mut lo = state.detail_season;
                    let mut hi = state.detail_season + 1;
                    // Expand from the selected tab, alternating right then left.
                    let sel_w = widths[state.detail_season];
                    used += sel_w;
                    loop {
                        let mut grew = false;
                        if right < seasons.len() && used + gap + widths[right] <= max_right - 136.0
                        {
                            used += gap + widths[right];
                            hi = right + 1;
                            right += 1;
                            grew = true;
                        }
                        if left > 0 && used + gap + widths[left - 1] <= max_right - 136.0 {
                            used += gap + widths[left - 1];
                            lo = left - 1;
                            left -= 1;
                            grew = true;
                        }
                        if !grew {
                            break;
                        }
                    }
                    let _ = (&mut widths, &mut hi);
                    let mut x = 136.0;
                    let has_left = lo > 0;
                    let has_right = hi < seasons.len();
                    if has_left {
                        text_vcenter(p, "‹", x + 10.0, 572.0, 30, SAND, 1, FACE_BOLD);
                        x += 28.0;
                    }
                    for (i, season) in seasons.iter().enumerate().take(hi).skip(lo) {
                        let w = (text_width(&season.label, 28, FACE_MED) + 40.0).max(64.0);
                        let r = Rect::new(x, 544.0, w, 56.0);
                        let is_sel = i == state.detail_season;
                        let is_focus = seasons_zone && is_sel;
                        if is_focus {
                            pill(p, r, fire(), &season.label, INK, 28);
                        } else if is_sel {
                            p.rect(
                                r,
                                28.0,
                                [1.0, 0.94, 0.86, 0.13],
                                [1.0, 0.94, 0.86, 0.10],
                                0.0,
                            );
                            p.rring(r, 28.0, 1.6, with_alpha(CREAM, 0.34));
                            text_vcenter(
                                p,
                                &season.label,
                                r.x + r.w * 0.5,
                                572.0,
                                28,
                                CREAM,
                                1,
                                FACE_MED,
                            );
                        } else {
                            text_vcenter(
                                p,
                                &season.label,
                                r.x + r.w * 0.5,
                                572.0,
                                28,
                                SAND,
                                1,
                                FACE_MED,
                            );
                        }
                        x += w + 8.0;
                    }
                    if has_right && x + 22.0 <= 1420.0 {
                        text_vcenter(p, "›", x + 10.0, 572.0, 30, SAND, 1, FACE_BOLD);
                    }
                } else {
                    let label = format!(
                        "{} {}",
                        if season.number == 0 { "" } else { "Season" },
                        season.label
                    );
                    let label = label.trim().to_owned();
                    text_vcenter(p, &label, 136.0, 572.0, 28, CREAM, 0, FACE_BOLD);
                }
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
                } else if let Some(video) = shown_video {
                    format!(
                        "Episode {} of {}",
                        video.episode.unwrap_or(selected_episode_pos as u32 + 1),
                        selected_len
                    )
                } else {
                    String::new()
                };
                if !note.is_empty() {
                    text_vcenter(p, &note, 1784.0, 572.0, 26, SAND, 2, FACE_MED);
                }
            }
            // Episode rail.
            if let (Some(season), Some(_)) = (selected_season, shown_video) {
                let win = selected_len.saturating_sub(5);
                let start = selected_episode_pos.saturating_sub(2).min(win);
                let play_id = stream_video_id.as_deref();
                for slot in 0..5usize {
                    let pos = start + slot;
                    let Some(&v_idx) = season.episodes.get(pos) else {
                        break;
                    };
                    let Some(video) = meta.videos.get(v_idx) else {
                        break;
                    };
                    let x = 136.0 + slot as f32 * 334.0;
                    let r = Rect::new(x, 622.0, 312.0, 176.0);
                    let focused = focus_episode && pos == selected_episode_pos;
                    let is_play = play_id == Some(video.id.as_str());
                    let progress = crate::history::episode_progress(&meta.id, &video.id);
                    let watched = progress.as_ref().is_some_and(|p| p.finished);
                    let tint = if focused || is_play {
                        [1.0, 1.0, 1.0, 1.0]
                    } else if watched {
                        [0.56, 0.60, 0.66, 1.0]
                    } else {
                        [0.74, 0.78, 0.84, 1.0]
                    };
                    if let Some(tex) = state.touch_still(&video.id) {
                        p.tex(tex, r, 18.0, tint);
                    } else {
                        p.rect(
                            r,
                            18.0,
                            [1.0, 0.94, 0.86, 0.075],
                            [1.0, 0.94, 0.86, 0.055],
                            0.0,
                        );
                        p.rring(r, 18.0, 1.2, with_alpha(CREAM, 0.14));
                        let num = format!("{}", video.episode.unwrap_or(pos as u32 + 1));
                        text_vcenter(
                            p,
                            &num,
                            x + 156.0,
                            694.0,
                            64,
                            with_alpha(CREAM, 0.34),
                            1,
                            FACE_BOLD,
                        );
                    }
                    // Dark foot for the captions.
                    p.rect(
                        Rect::new(r.x + 1.0, r.y + 104.0, r.w - 2.0, 71.0),
                        16.0,
                        [0.02, 0.012, 0.025, 0.0],
                        [0.02, 0.012, 0.025, 0.80],
                        0.0,
                    );
                    let num_text = format!("{}", video.episode.unwrap_or(pos as u32 + 1));
                    text_vcenter(
                        p,
                        &num_text,
                        r.x + 16.0,
                        r.y + 124.0,
                        26,
                        CREAM,
                        0,
                        FACE_BOLD,
                    );
                    let num_w = text_width(&num_text, 26, FACE_BOLD);
                    let name = video.display_title().unwrap_or("").to_owned();
                    let name = ellipsis_to_fit(&name, 24, FACE_MED, 276.0 - num_w - 8.0);
                    text_vcenter(
                        p,
                        &name,
                        r.x + 16.0 + num_w + 8.0,
                        r.y + 124.0,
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
                                let bar = Rect::new(r.x + 16.0, r.y + 158.0, r.w - 32.0, 6.0);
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
                        p.rect(
                            Rect::new(r.x + 270.0, r.y + 12.0, 30.0, 30.0),
                            15.0,
                            CREAM,
                            CREAM,
                            0.0,
                        );
                        text_vcenter(p, "✓", r.x + 285.0, r.y + 27.0, 22, INK, 1, FACE_BOLD);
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
                        let outer = Rect::new(r.x - 5.0, r.y - 5.0, r.w + 10.0, r.h + 10.0);
                        p.rring(outer, 23.0, 5.0, fire());
                    } else if is_play {
                        let outer = Rect::new(r.x - 5.0, r.y - 5.0, r.w + 10.0, r.h + 10.0);
                        p.rring(outer, 23.0, 5.0, CREAM);
                    }
                }
            }
            // Episode heading + overview.
            if let Some(video) = shown_video {
                let title = video
                    .display_title()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Episode {}", video.episode.unwrap_or(0)));
                let title_w = text_width(&title, 32, FACE_BOLD).min(900.0);
                let title = ellipsis_to_fit(&title, 32, FACE_BOLD, 900.0);
                text_vcenter(p, &title, 136.0, 832.0, 32, CREAM, 0, FACE_BOLD);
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
                        1648.0 - title_w - 24.0,
                    );
                    text_vcenter(
                        p,
                        &line,
                        136.0 + title_w + 20.0,
                        832.0,
                        26,
                        SAND,
                        0,
                        FACE_MED,
                    );
                }
                let overview = video.overview.as_deref().unwrap_or("");
                if !overview.is_empty() {
                    let lines = wrap_lines(overview, 26, FACE_MED, 1648.0, 2);
                    for (i, line) in lines.iter().enumerate() {
                        text_vcenter(
                            p,
                            line,
                            136.0,
                            869.0 + i as f32 * 34.0,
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
        // ---- Film sheet: synopsis left, sources right ----
        let synopsis = meta.description.clone().unwrap_or_default();
        let lines = wrap_lines(&synopsis, 30, FACE_MED, 900.0, 5);
        for (i, line) in lines.iter().enumerate() {
            text_vcenter(
                p,
                line,
                136.0,
                572.0 + i as f32 * 42.0,
                30,
                with_alpha(CREAM, 0.94),
                0,
                FACE_MED,
            );
        }
        let mut y = 572.0 + lines.len().max(1) as f32 * 42.0 + 16.0;
        let genres = meta
            .genres
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let director = meta.director.join(", ");
        let cast = meta
            .cast
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        for (label, value) in [("Genre", genres), ("Director", director), ("Cast", cast)] {
            if value.trim().is_empty() {
                continue;
            }
            let value = ellipsis_to_fit(value.trim(), 26, FACE_BOLD, 770.0);
            text_vcenter(p, label, 136.0, y, 26, SAND, 0, FACE_MED);
            text_vcenter(p, &value, 266.0, y, 26, CREAM, 0, FACE_BOLD);
            y += 40.0;
        }
        source_list_area(
            p,
            state,
            &meta.id,
            &rows,
            stream_loading,
            problem,
            state.detail_zone == DetailZone::Sources,
            state.detail_source,
            picked,
            None,
        );
    }

    // ---- Play / Restart + words ----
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
    let action_label = if let Some(problem) = problem {
        if rows.is_empty() && !stream_loading {
            match problem {
                torbox_ui::StreamProblem::NoAddon => "Open Settings",
                torbox_ui::StreamProblem::Empty => "Search again",
                _ => "Try again",
            }
        } else if resume.is_some() {
            "Resume"
        } else {
            "Play"
        }
    } else if resume.is_some() {
        "Resume"
    } else {
        "Play"
    };
    let play_w = (text_width(action_label, 30, FACE_BOLD) + 112.0).max(200.0);
    let play_r = Rect::new(136.0, 940.0, play_w, 68.0);
    let zone = state.detail_zone;
    let play_focused = zone == DetailZone::Play;
    let disabled = selected_not_out && problem.is_none() && !stream_loading;
    let fill = if disabled {
        with_alpha(fire(), 0.34)
    } else {
        fire()
    };
    if play_focused && !disabled {
        p.rect(play_r, 34.0, fire(), fire(), 0.0);
        text_vcenter(
            p,
            action_label,
            play_r.x + play_r.w * 0.5,
            974.0,
            30,
            INK,
            1,
            FACE_BOLD,
        );
    } else {
        p.rect(play_r, 34.0, fill, fill, 0.0);
        p.rring(
            play_r,
            34.0,
            1.6,
            with_alpha(CREAM, if disabled { 0.15 } else { 0.55 }),
        );
        text_vcenter(
            p,
            action_label,
            play_r.x + play_r.w * 0.5,
            974.0,
            30,
            if disabled {
                with_alpha(CREAM, 0.55)
            } else {
                CREAM
            },
            1,
            FACE_BOLD,
        );
    }

    let mut words_x = play_r.x + play_r.w + 24.0;
    if resume.is_some() && !disabled {
        let restart_r = Rect::new(words_x, 940.0, 68.0, 68.0);
        let restart_focused = zone == DetailZone::Restart;
        if restart_focused {
            p.rect(restart_r, 34.0, fire(), fire(), 0.0);
            text_vcenter(p, "↻", restart_r.x + 34.0, 974.0, 36, INK, 1, FACE_BOLD);
        } else {
            p.rect_rimmed_w(
                restart_r,
                34.0,
                [1.0, 0.94, 0.86, 0.11],
                [1.0, 0.94, 0.86, 0.06],
                with_alpha(CREAM, 0.38),
                1.4,
                1.4,
            );
            text_vcenter(p, "↻", restart_r.x + 34.0, 974.0, 36, CREAM, 1, FACE_BOLD);
        }
        words_x = restart_r.x + restart_r.w + 32.0;
    }

    if is_series && !state.detail_sources_open() {
        // Sources button on the series sheet (right side of Play).
        let btn = Rect::new(1264.0, 940.0, 520.0, 68.0);
        let focused = zone == DetailZone::SourcesButton;
        let top_line = if let Some(row) = rows.get(picked).filter(|_| !stream_loading) {
            row.picture.clone()
        } else if stream_loading {
            "Finding sources".to_owned()
        } else if let Some(problem) = problem {
            problem.message().to_owned()
        } else {
            "No sources yet".to_owned()
        };
        let bottom_line = if rows.is_empty() {
            if stream_loading {
                if play_label.is_empty() {
                    String::new()
                } else {
                    format!("for {play_label}")
                }
            } else if let Some(problem) = problem {
                problem.hint().to_owned()
            } else {
                String::new()
            }
        } else if play_picked.is_some() && play_picked != Some(0) {
            "Your pick".to_owned()
        } else {
            "Best match".to_owned()
        };
        if focused {
            p.rect(btn, 34.0, fire(), fire(), 0.0);
        } else {
            p.rect_rimmed_w(
                btn,
                34.0,
                [1.0, 0.94, 0.86, 0.085],
                [1.0, 0.94, 0.86, 0.05],
                with_alpha(CREAM, 0.30),
                1.4,
                1.4,
            );
        }
        let main = if focused { INK } else { CREAM };
        let rest = if focused { INK } else { SAND };
        // Small picture mark.
        p.rect(
            Rect::new(btn.x + 22.0, btn.y + 18.0, 32.0, 32.0),
            10.0,
            with_alpha(main, 0.14),
            with_alpha(main, 0.14),
            0.0,
        );
        p.rect(
            Rect::new(btn.x + 28.0, btn.y + 28.0, 20.0, 12.0),
            3.0,
            main,
            main,
            0.0,
        );
        let top_line = ellipsis_to_fit(&top_line, 26, FACE_BOLD, 300.0);
        text_vcenter(
            p,
            &top_line,
            btn.x + 68.0,
            btn.y + 25.0,
            26,
            main,
            0,
            FACE_BOLD,
        );
        let bottom_line = ellipsis_to_fit(&bottom_line, 24, FACE_MED, 300.0);
        text_vcenter(
            p,
            &bottom_line,
            btn.x + 68.0,
            btn.y + 52.0,
            24,
            rest,
            0,
            FACE_MED,
        );
        if !rows.is_empty() {
            let count = format!("{} sources", rows.len());
            text_vcenter(
                p,
                &count,
                btn.x + btn.w - 46.0,
                btn.y + 34.0,
                26,
                main,
                2,
                FACE_BOLD,
            );
            text_vcenter(
                p,
                "›",
                btn.x + btn.w - 26.0,
                btn.y + 34.0,
                30,
                main,
                2,
                FACE_BOLD,
            );
        }
    }

    // Words beside Play.
    let words_w = if is_series {
        if state.detail_sources_open() || zone == DetailZone::Sources {
            1104.0 - 32.0 - words_x
        } else if zone == DetailZone::SourcesButton {
            1264.0 - 32.0 - words_x
        } else {
            1784.0 - words_x
        }
    } else {
        1784.0 - words_x
    };
    let play_using = rows.get(picked);
    let mut line1;
    let mut line2;
    if let Some(err) = play_error.as_deref().filter(|e| !e.is_empty()) {
        let _ = err;
        line1 = "That source didn't start".to_owned();
        line2 = "Try another source".to_owned();
    } else if stream_loading {
        if auto_play {
            line1 = "Starting when a source is found".to_owned();
            line2 = "Back cancels".to_owned();
        } else {
            line1 = "Finding sources".to_owned();
            line2 = if is_series && !play_label.is_empty() {
                play_label.clone()
            } else {
                String::new()
            };
        }
    } else if let Some(problem) = problem {
        line1 = match problem {
            torbox_ui::StreamProblem::NoAddon => "No stream addon set up".to_owned(),
            torbox_ui::StreamProblem::Empty => "Nothing to play yet".to_owned(),
            torbox_ui::StreamProblem::Unreachable => "No sources loaded".to_owned(),
            torbox_ui::StreamProblem::BadAnswer => "No sources loaded".to_owned(),
        };
        line2 = problem.hint().to_owned();
    } else if let Some(row) = play_using.filter(|_| !rows.is_empty()) {
        let runtime_mins = meta.runtime.as_deref().and_then(parse_runtime_minutes);
        let (remaining_label, ends) = if let Some(resume_ms) = resume {
            let total = runtime_mins.unwrap_or(0) as i64 * 60_000;
            let remaining_ms = (total - resume_ms).max(60_000);
            let remaining_mins = (remaining_ms / 60_000) as u32;
            (
                runtime_label(remaining_mins),
                ends_text(remaining_mins).unwrap_or_default(),
            )
        } else {
            let mins = runtime_mins.unwrap_or(0);
            (runtime_label(mins), ends_text(mins).unwrap_or_default())
        };
        let show_source_line =
            is_series && (state.detail_sources_open() || zone == DetailZone::Sources);
        if is_series && !show_source_line {
            line1 = if resume.is_some() {
                format!("{play_label} · {remaining_label} left")
            } else if runtime_mins.is_some() {
                format!("{play_label} · {remaining_label}")
            } else {
                play_label.clone()
            };
            line2 = if ends.is_empty() {
                "When a source is ready".to_owned()
            } else {
                ends.clone()
            };
        } else {
            let source_name = if play_picked.is_some() && play_picked != Some(0) {
                format!("Your pick, {}", row.picture)
            } else {
                format!("Best match, {}", row.picture)
            };
            line1 = source_name;
            line2 = if resume.is_some() && runtime_mins.is_some() {
                if ends.is_empty() {
                    format!("{remaining_label} left")
                } else {
                    format!("{remaining_label} left  ·  {ends}")
                }
            } else if ends.is_empty() {
                String::new()
            } else {
                ends.clone()
            };
            // Show the row's detail as a smaller third cue? Keep two-line contract; fold into line2
            // only when there is no Ends time.
            if line2.is_empty() && !row.detail.is_empty() {
                line1 = format!(
                    "{line1} · {}",
                    ellipsis_to_fit(&row.detail, 24, FACE_MED, 300.0)
                );
            }
        }
    } else {
        line1 = "Nothing to play yet".to_owned();
        line2 = String::new();
    }
    if line1.is_empty() {
        line1 = "No sources yet".to_owned();
    }
    if let Some(note) = play_note.as_deref().filter(|n| !n.is_empty()) {
        if play_error.is_none() && !stream_loading && problem.is_none() {
            line2 = note.to_owned();
        }
    }
    let line1 = ellipsis_to_fit(&line1, 28, FACE_BOLD, words_w.max(120.0));
    text_vcenter(p, &line1, words_x, 960.0, 28, CREAM, 0, FACE_BOLD);
    if !line2.is_empty() {
        let line2 = ellipsis_to_fit(&line2, 26, FACE_MED, words_w.max(120.0));
        text_vcenter(p, &line2, words_x, 993.0, 26, SAND, 0, FACE_MED);
    }
}

/// Lamplight Movies/Series contact sheet: a 6-column poster wall, two rows visible, scrolling
/// as the focus moves down the catalog. Focused poster develops in full colour with the Fire ring.
pub fn draw_catalog(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    focus: Option<u32>,
    kind: &str,
) {
    state.upload_pending();
    let (loading, error, items) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.catalog.loading,
            model.catalog.error.clone(),
            model.catalog.items.clone(),
        )
    };
    let title = if kind == "series" { "Series" } else { "Movies" };
    text_vcenter(p, title, MARGIN, TITLE_Y, 54, CREAM, 0, FACE_BOLD);
    if loading {
        text_vcenter(
            p,
            "Loading titles…",
            MARGIN,
            SUBTITLE_Y,
            26,
            SAND,
            0,
            FACE_MED,
        );
        text_vcenter(p, "Loading…", MARGIN, 360.0, 32, SAND, 0, FACE_MED);
        return;
    }
    if let Some(err) = error {
        let line = ellipsis_to_fit(&err, 26, FACE_MED, CONTENT_W);
        text_vcenter(p, &line, MARGIN, SUBTITLE_Y, 26, SAND, 0, FACE_MED);
        return;
    }
    let sub = format!("Popular on Cinemeta  ·  {} titles", items.len());
    text_vcenter(p, &sub, MARGIN, SUBTITLE_Y, 26, SAND, 0, FACE_MED);
    if items.is_empty() {
        text_vcenter(
            p,
            "No titles in this catalog.",
            MARGIN,
            360.0,
            32,
            SAND,
            0,
            FACE_MED,
        );
        return;
    }
    // Grid: 7 columns of 216x324 with 36px gaps filling 96..1824 exactly (same poster size as
    // Home and Search).
    const COLS: usize = 7;
    const POSTER_W: f32 = 216.0;
    const POSTER_H: f32 = 324.0;
    let gap_x = (CONTENT_W - COLS as f32 * POSTER_W) / (COLS as f32 - 1.0);
    const Y0: f32 = BODY_Y;
    const PITCH_Y: f32 = 394.0;
    let x0 = MARGIN;
    let selected = focus
        .map(|value| value as usize)
        .unwrap_or(if kind == "series" {
            state.catalog_focus[1]
        } else {
            state.catalog_focus[0]
        });
    let selected = selected.min(items.len().saturating_sub(1));
    if kind == "series" {
        state.catalog_focus[1] = selected;
    } else {
        state.catalog_focus[0] = selected;
    }
    let selected_row = selected / COLS;
    let total_rows = items.len().div_ceil(COLS);
    let mut start_row = selected_row.saturating_sub(1);
    if start_row + 2 > total_rows {
        start_row = total_rows.saturating_sub(2);
    }
    let start = start_row * COLS;
    let missing: Vec<MetaPreview> = items
        .iter()
        .skip(start)
        .take(COLS * 2)
        .filter(|item| !state.plates.contains_key(&item.id))
        .cloned()
        .collect();
    if !missing.is_empty() {
        queue_posters(shared.clone(), missing);
    }
    for slot in 0..(COLS * 2) {
        let idx = start_row * COLS + slot;
        let Some(item) = items.get(idx) else {
            break;
        };
        let slot_row = slot / COLS;
        let col = slot % COLS;
        let poster = Rect::new(
            x0 + col as f32 * (POSTER_W + gap_x),
            Y0 + slot_row as f32 * PITCH_Y,
            POSTER_W,
            POSTER_H,
        );
        let focused = idx == selected;
        if let Some((full, rest)) = state.touch_plate(&item.id) {
            p.tex(
                if focused { full } else { rest },
                poster,
                22.0,
                [1.0, 1.0, 1.0, 1.0],
            );
        } else {
            p.rect(
                poster,
                22.0,
                with_alpha(ink(0), 0.94),
                with_alpha(ink(0), 0.94),
                0.0,
            );
            let initial: String = item
                .name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            text_vcenter(
                p,
                &initial,
                poster.x + POSTER_W * 0.5,
                poster.y + POSTER_H * 0.5,
                64,
                DUST,
                1,
                FACE_BOLD,
            );
        }
        if focused {
            p.rring(poster, 22.0, 4.0, fire());
        } else {
            p.rring(poster, 22.0, 1.4, with_alpha(CREAM, 0.12));
        }
        // Fixed caption size for every poster so rows read as one sheet; long names ellipsis.
        let t_name = ellipsis_to_fit(&item.name, 24, FACE_BOLD, POSTER_W);
        text_vcenter(
            p,
            &t_name,
            poster.x,
            poster.y + POSTER_H + 26.0,
            24,
            if focused { CREAM } else { SAND },
            0,
            FACE_BOLD,
        );
        let year = item
            .release_info
            .as_deref()
            .or(item.released.as_deref())
            .unwrap_or("")
            .chars()
            .take(4)
            .collect::<String>();
        let mut sub = Vec::new();
        if !year.is_empty() {
            sub.push(year);
        }
        if let Some(rating) = item.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
            sub.push(format!("IMDb {rating}"));
        }
        text_vcenter(
            p,
            &sub.join("  ·  "),
            poster.x,
            poster.y + POSTER_H + 54.0,
            21,
            DUST,
            0,
            FACE_MED,
        );
    }
}

/// Lamplight Settings: account status summary and large action rows.
pub fn draw_settings(p: Painter, shared: &Shared, focus: Option<u32>) {
    let (status, email, plan, count, labels) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.status.clone(),
            model.user.as_ref().and_then(|user| user.email.clone()),
            torbox_ui::plan_name(model.user.as_ref().and_then(|user| user.plan)),
            model.library.len(),
            torbox_ui::settings_labels(&model),
        )
    };
    let addon_configured = torbox_ui::stream_addon_base().is_some();
    text_vcenter(p, "Settings", MARGIN, TITLE_Y, 54, CREAM, 0, FACE_BOLD);
    text_vcenter(
        p,
        "Account, sources and downloads.",
        MARGIN,
        SUBTITLE_Y,
        26,
        SAND,
        0,
        FACE_MED,
    );
    let card = Rect::new(MARGIN, BODY_Y, CONTENT_W, 118.0);
    glass(p, card, 28.0, true, None);
    p.rring(card, 28.0, 1.4, with_alpha(CREAM, 0.18));
    let (state_line, detail_line) = match &status {
        torbox_ui::Status::SignedIn => (
            format!(
                "TorBox connected{}",
                email
                    .as_deref()
                    .map(|value| format!(" · {value}"))
                    .unwrap_or_default()
            ),
            format!(
                "{plan} plan  ·  {count} items cached  ·  Stream addon {}",
                if addon_configured {
                    "configured"
                } else {
                    "not configured"
                }
            ),
        ),
        torbox_ui::Status::SignedOut => (
            "TorBox not connected".to_string(),
            format!(
                "Choose Connect TorBox account below  ·  Stream addon {}",
                if addon_configured {
                    "configured"
                } else {
                    "not configured"
                }
            ),
        ),
        torbox_ui::Status::Starting | torbox_ui::Status::Checking => (
            "Checking TorBox account…".to_string(),
            format!(
                "Stream addon {}",
                if addon_configured {
                    "configured"
                } else {
                    "not configured"
                }
            ),
        ),
        torbox_ui::Status::Awaiting { .. } => (
            "Waiting for TorBox sign-in…".to_string(),
            "Enter the code shown on the TorBox page.".to_string(),
        ),
    };
    let card_line1 = ellipsis_to_fit(&state_line, 30, FACE_BOLD, CONTENT_W - 2.0 * PAD);
    let card_line2 = ellipsis_to_fit(&detail_line, 23, FACE_MED, CONTENT_W - 2.0 * PAD);
    text_vcenter(
        p,
        &card_line1,
        MARGIN + PAD,
        BODY_Y + 42.0,
        30,
        CREAM,
        0,
        FACE_BOLD,
    );
    text_vcenter(
        p,
        &card_line2,
        MARGIN + PAD,
        BODY_Y + 82.0,
        23,
        SAND,
        0,
        FACE_MED,
    );

    let mut y = BODY_Y + 160.0;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::new(MARGIN, y, CONTENT_W, 76.0);
        // While the top bar owns focus nothing in the rows is painted as focused.
        let focused = focus == Some(i as u32);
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
            r.y + 38.0,
            29,
            if focused { INK } else { CREAM },
            0,
            FACE_BOLD,
        );
        let note = if *label == "Stream addon" {
            if addon_configured {
                "configured"
            } else {
                "not configured"
            }
        } else if *label == "Playback & display" {
            "TV defaults"
        } else if *label == "About Nuvio" {
            "Nuvio 0.10.0"
        } else {
            ""
        };
        if !note.is_empty() {
            text_vcenter(
                p,
                note,
                r.x + r.w - PAD,
                r.y + 38.0,
                23,
                if focused { INK } else { SAND },
                2,
                FACE_MED,
            );
        }
        y += 88.0;
    }
}

/// Lamplight Library: signed-out connection prompt or the TorBox download rows.
pub fn draw_library(p: Painter, shared: &Shared, focus: Option<u32>) {
    let (signed_in, loading, error, items) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.status == torbox_ui::Status::SignedIn,
            model.library_view.loading,
            model.library_view.error.clone(),
            model.library_view.items.clone(),
        )
    };
    text_vcenter(p, "Library", MARGIN, TITLE_Y, 54, CREAM, 0, FACE_BOLD);
    if !signed_in {
        text_vcenter(
            p,
            "Connect TorBox to see your downloads and stream them instantly.",
            MARGIN,
            SUBTITLE_Y,
            26,
            SAND,
            0,
            FACE_MED,
        );
        let row = Rect::new(MARGIN, BODY_Y, 560.0, 84.0);
        let focused = focus == Some(0);
        if focused {
            p.rect(row, 42.0, fire(), fire(), 0.0);
            p.rring(row, 42.0, 2.0, with_alpha(CREAM, 0.30));
        } else {
            p.rect_rimmed_w(
                row,
                42.0,
                [1.0, 0.94, 0.86, 0.10],
                [1.0, 0.94, 0.86, 0.06],
                with_alpha(CREAM, 0.4),
                1.6,
                1.6,
            );
        }
        text_vcenter(
            p,
            "Connect TorBox",
            row.x + row.w * 0.5,
            row.y + 42.0,
            30,
            if focused { INK } else { CREAM },
            1,
            FACE_BOLD,
        );
        return;
    }
    if loading {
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
        return;
    }
    let count_line = format!("{} downloads in TorBox", items.len());
    text_vcenter(p, &count_line, MARGIN, SUBTITLE_Y, 26, SAND, 0, FACE_MED);
    if items.is_empty() {
        text_vcenter(p, "No downloads yet.", MARGIN, 360.0, 32, SAND, 0, FACE_MED);
        return;
    }
    let selected = (focus.unwrap_or(0) as usize).min(items.len().saturating_sub(1));
    let start = selected.saturating_sub(6);
    for (slot, item) in items.iter().skip(start).take(7).enumerate() {
        let idx = start + slot;
        let r = Rect::new(MARGIN, BODY_Y + slot as f32 * 92.0, CONTENT_W, 80.0);
        let focused = focus == Some(idx as u32);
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
        let name = item
            .name
            .clone()
            .unwrap_or_else(|| "Untitled download".into());
        let name = ellipsis_to_fit(&name, 30, FACE_BOLD, CONTENT_W - 2.0 * PAD);
        text_vcenter(
            p,
            &name,
            r.x + PAD,
            r.y + 40.0,
            29,
            if focused { INK } else { CREAM },
            0,
            FACE_BOLD,
        );
    }
}

/// A bordered Lamplight action row shared by the TorBox sign-in page.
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
                "Open library to browse your TorBox downloads.",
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

fn focused_id(shared: &Shared, state: &State) -> String {
    let model = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    row_items(&model, state.row)
        .get(state.row_focus[state.row.min(2)])
        .map(|item| item.id.clone())
        .unwrap_or_default()
}

/// Static valley base, then the focused title's picture full-bleed under the bar. The top bar
/// glass sits on a soft continuation of the picture (not sharp art); the picture dissolves into
/// the ground through blue noise before the card row. No frame, no cropped faces: the hero is
/// cropped from 6% below the image top and ends at y 624.
fn draw_backdrop(p: Painter, state: &mut State, now: u32, _view: &Option<FocusView>) {
    let _ = now;
    paint_canvas(p);
    let Some(id) = state.sky_shown.clone() else {
        return;
    };
    let Some(tex) = state.touch_sky(&id) else {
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
        [0.0, 0.040, 1.0, 0.6178],
        Rect::new(0.0, 0.0, W, 624.0),
        0.0,
        [1.0, 1.0, 1.0, alpha],
    );
    // Blue-noise dissolve of the last 100px into the ground.
    if state.dissolve != 0 {
        p.tex(
            state.dissolve,
            Rect::new(0.0, 524.0, W, 118.0),
            0.0,
            [1.0, 1.0, 1.0, alpha],
        );
    }
}
