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

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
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

fn blue_noise() -> &'static [f32] {
    static NOISE: OnceLock<Vec<f32>> = OnceLock::new();
    NOISE.get_or_init(|| {
        const SIDE: usize = 64;
        let count = SIDE * SIDE;
        let mut out = vec![0.0f32; count];
        let mut near = vec![0.0f64; count];
        let mut state = 7u64;
        for n in &mut near {
            state = (state * 16807) % 2_147_483_647;
            *n = (state as f64 / 2_147_483_647.0) * 1e-3;
        }
        for rank in 0..count {
            let mut place = 0usize;
            for i in 1..count {
                if near[i] < near[place] {
                    place = i;
                }
            }
            out[place] = rank as f32 / count as f32;
            near[place] = f64::INFINITY;
            let px = (place % SIDE) as isize;
            let py = (place / SIDE) as isize;
            for dy in -7..=7isize {
                for dx in -7..=7isize {
                    let x = (px + dx + SIDE as isize) % SIDE as isize;
                    let y = (py + dy + SIDE as isize) % SIDE as isize;
                    near[(y * SIDE as isize + x) as usize] +=
                        (-((dx * dx + dy * dy) as f64) / 4.2).exp();
                }
            }
        }
        out
    })
}

fn noise_at(x: usize, y: usize) -> f32 {
    blue_noise()[(y % 64) * 64 + (x % 64)]
}

const VALLEY_W: usize = 960;
const VALLEY_H: usize = 540;

fn ink(i: usize) -> [f32; 4] {
    let c = DUSK[i];
    [c[0], c[1], c[2], 1.0]
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn ridge_y_art(x: f32, base: f32, amp: f32, phase: f32) -> f32 {
    base + amp * (x * 0.012 + phase).sin()
        + amp * 0.48 * (x * 0.029 + phase * 2.3).sin()
        + amp * 0.22 * (x * 0.071 + phase * 0.7).sin()
}

fn pine_mask(x: i32, y: i32, cx: i32, base_y: i32, height: i32, width: i32) -> bool {
    if y < base_y - height || y > base_y || x < cx - width || x > cx + width {
        return false;
    }
    let t = (y - (base_y - height)) as f32 / height as f32;
    let half = (width as f32 * t).max(1.0);
    // Tiered boughs: alternate widening shelves.
    let tier = (t * 7.0) % 1.0;
    let shelf = if tier < 0.82 {
        (t * 0.92 + 0.08 * (tier / 0.82)).min(1.0)
    } else {
        (t * 0.92).max(0.0)
    };
    let span = half * shelf / t.max(0.08);
    (x as f32 - cx as f32).abs() <= span.min(half)
}

/// Builds the Lamplight valley (Dusk): sky, low sun, layered ridges, pines and the lookout with
/// its lamp-lit window. Printed at 960x540 and shown at 2x so every grain sits on the 2px grid.
fn build_valley_rgba() -> Vec<u8> {
    let mut out = vec![0u8; VALLEY_W * VALLEY_H * 4];
    const HORIZON: f32 = 306.0;
    const SUN: (f32, f32) = (752.0, 148.0);
    let mut pines: Vec<(i32, i32, i32, i32)> = Vec::new();
    for (i, &(cx, base, h, w)) in [
        (40, 338, 108, 22),
        (86, 344, 138, 26),
        (128, 336, 92, 20),
        (196, 322, 74, 16),
        (242, 330, 104, 22),
        (290, 325, 68, 15),
        (345, 332, 96, 20),
        (402, 340, 122, 24),
        (458, 326, 78, 17),
        (520, 318, 62, 14),
        (566, 330, 98, 20),
        (640, 340, 132, 25),
        (704, 326, 82, 17),
        (918, 330, 86, 18),
        (944, 342, 124, 24),
    ]
    .iter()
    .enumerate()
    {
        let _ = i;
        pines.push((cx, base, h, w));
    }

    for y in 0..VALLEY_H {
        let fy = y as f32;
        for x in 0..VALLEY_W {
            let fx = x as f32;
            let grain = (noise_at(x, y) - 0.5) * 0.035;

            // Sky: deep Dusk violet at the top warming toward the horizon.
            let mut col = if fy > HORIZON {
                with_alpha(ink(0), 1.0)
            } else if fy < 120.0 {
                mix(ink(0), ink(1), (fy / 120.0).powf(1.15))
            } else if fy < 240.0 {
                mix(ink(1), ink(2), (fy - 120.0) / 120.0)
            } else {
                mix(
                    ink(2),
                    ink(3),
                    ((fy - 240.0) / (HORIZON - 240.0)).clamp(0.0, 1.0) * 0.72,
                )
            };

            // Low sun disc and warm glow.
            if fy <= HORIZON + 8.0 {
                let dx = fx - SUN.0;
                let dy = fy - SUN.1;
                let d = (dx * dx + dy * dy).sqrt();
                if d < 40.0 {
                    let edge = clamp01((40.0 - d) / 3.0);
                    col = mix(col, ink(5), edge);
                }
                let glow = (-(d * d) / (2.0 * 190.0 * 190.0)).exp();
                let glow2 = (-(d * d) / (2.0 * 80.0 * 80.0)).exp();
                col = mix(col, ink(4), (glow * 0.42 + glow2 * 0.30).min(0.82));
            }

            // Layered ridges.
            let far = ridge_y_art(fx, 250.0, 16.0, 0.35);
            let mid = ridge_y_art(fx, 273.0, 12.0, 1.9);
            let near = ridge_y_art(fx, 298.0, 10.0, 3.1);
            if fy >= far {
                col = mix(ink(1), ink(2), 0.42);
                if fy - far < 1.6 {
                    col = mix(col, ink(3), 0.45);
                }
            }
            if fy >= mid {
                col = mix(ink(0), ink(1), 0.65);
                if fy - mid < 1.5 {
                    col = mix(col, ink(4), 0.34);
                }
            }
            if fy >= near {
                col = mix(ink(0), [0.035, 0.018, 0.045, 1.0], 0.55);
                if fy - near < 1.4 {
                    col = mix(col, ink(3), 0.32);
                }
            }

            // Pines in silhouette, rooted on the near ridge.
            for &(cx, base, h, w) in &pines {
                if (x as i32 - cx).abs() <= w
                    && y as i32 <= base
                    && y as i32 >= base - h
                    && pine_mask(x as i32, y as i32, cx, base, h, w)
                {
                    col = [0.055, 0.027, 0.066, 1.0];
                }
            }

            // Lookout tower silhouette.
            if let Some(tower) = lookout_pixel(x as i32, y as i32) {
                col = tower;
            }

            // Ground: deep T0 with a fine grain; the UI cards sit on this. The horizon blends
            // into the ground over a soft band so pages without artwork have no hard line.
            if fy >= 300.0 {
                let g = mix(
                    with_alpha(ink(0), 1.0),
                    [0.047, 0.027, 0.055, 1.0],
                    ((fy - 316.0) / 224.0).clamp(0.0, 1.0) * 0.55,
                );
                let t = ((fy - 300.0) / 30.0).clamp(0.0, 1.0);
                col = mix(col, g, t);
            }

            let n = grain;
            let i = (y * VALLEY_W + x) * 4;
            out[i] = ((clamp01(col[0] + n) * 255.0).round()) as u8;
            out[i + 1] = ((clamp01(col[1] + n) * 255.0).round()) as u8;
            out[i + 2] = ((clamp01(col[2] + n) * 255.0).round()) as u8;
            out[i + 3] = 255;
        }
    }
    out
}

/// The lookout at x ~856, standing on the ridge; returns Some(colour) inside its silhouette,
/// including the three warm windows when the lamp is lit.
fn lookout_pixel(x: i32, y: i32) -> Option<[f32; 4]> {
    let cx = 856;
    let base = 306; // art-pixel ridge base
    let dark = [0.064, 0.031, 0.072, 1.0];
    let lamp = [1.0, 0.784, 0.494, 1.0];
    // Support legs splay from the cabin to the base.
    let leg_top = 245;
    if (232..=base).contains(&y) {
        let t = (y - leg_top) as f32 / (base - leg_top) as f32;
        let spread = 16.0 + t * 12.0;
        let left = (cx as f32 - spread).round() as i32;
        let right = (cx as f32 + spread).round() as i32;
        if (x - left).abs() <= 1 || (x - right).abs() <= 1 {
            return Some(dark);
        }
        if (y == 264 || y == 265 || y == 284 || y == 285)
            && (cx - spread as i32 + 2..=cx + spread as i32 - 2).contains(&x)
        {
            return Some(dark);
        }
    }
    // Deck.
    if (242..=246).contains(&y) && (cx - 34..=cx + 34).contains(&x) {
        return Some(dark);
    }
    // Cabin body.
    if (204..=242).contains(&y) && (cx - 26..=cx + 26).contains(&x) {
        // Three lit windows.
        if (211..=226).contains(&y) {
            for wx in [cx - 19, cx - 5, cx + 9] {
                if (wx..=wx + 9).contains(&x) {
                    return Some(lamp);
                }
            }
        }
        return Some(dark);
    }
    // Pitched roof (triangle/trapezoid).
    if (186..=204).contains(&y) {
        let t = (y - 186) as f32 / 18.0;
        let half = (6.0 + t * 28.0).round() as i32;
        if (cx - half..=cx + half).contains(&x) {
            return Some(dark);
        }
    }
    None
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
    plates: HashMap<String, PlateArt>,
    skies: HashMap<String, Vec<u8>>,
    /// Per-title accent colour extracted from the artwork (drives the dynamic UI palette).
    accents: HashMap<String, [f32; 4]>,
    pending_plates: HashSet<String>,
    pending_skies: HashSet<String>,
    failed_plates: HashSet<String>,
    failed_skies: HashSet<String>,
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
    lock_art().skies.contains_key(id)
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
pub fn queue_posters(shared: Shared, items: Vec<MetaPreview>) {
    let backdrop_prefetch: Vec<String> = items.iter().take(6).map(background_url).collect();
    let jobs: Vec<(String, String)> = items
        .iter()
        .filter_map(|item| poster_url(item).map(|url| (item.id.clone(), url)))
        .collect();
    crate::cache::prefetch_images(backdrop_prefetch);
    if jobs.is_empty() {
        return;
    }
    thread::spawn(move || {
        for (id, url) in jobs {
            {
                let mut store = lock_art();
                if store.plates.contains_key(&id)
                    || store.pending_plates.contains(&id)
                    || store.failed_plates.contains(&id)
                {
                    continue;
                }
                store.pending_plates.insert(id.clone());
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
            torbox_ui::notify_changed(&shared);
        }
    });
}

fn queue_sky(shared: &Shared, id: String, url: String) {
    {
        let mut store = lock_art();
        if store.skies.contains_key(&id)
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

/// Which control on the Detail sheet owns the arrows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DetailZone {
    Play,
    Sources,
    Episodes,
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
        logo: None,
        description: None,
        release_info: meta.release_info.clone(),
        released: meta.released.clone(),
        imdb_rating: meta.imdb_rating.clone(),
        genres: Vec::new(),
        runtime: meta.runtime.clone(),
    };
    queue_posters(shared.clone(), vec![preview.clone()]);
    queue_sky(shared, meta.id.clone(), background_url(&preview));
}

struct Textures {
    valley: u32,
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
        let valley = build_valley_rgba();
        let dissolve = build_dissolve_rgba();
        Textures {
            valley: upload_nearest(&valley, VALLEY_W as u32, VALLEY_H as u32),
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
}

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
    skies: HashMap<String, u32>,
    valley: u32,
    dissolve: u32,
    search_result: Option<usize>,
    detail_key: Option<(String, String)>,
    detail_zone: DetailZone,
    detail_source: usize,
    detail_episode: usize,
    catalog_key: String,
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
            valley: 0,
            dissolve: 0,
            search_result: None,
            detail_key: None,
            detail_zone: DetailZone::Play,
            detail_source: 0,
            detail_episode: 0,
            catalog_key: String::new(),
            catalog_focus: [0, 0],
            search_kept: None,
            splash_start: None,
            splash_release: None,
            splash_done: false,
        }
    }
}

impl State {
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

    pub fn detail_episode(&self) -> usize {
        self.detail_episode
    }

    pub fn set_detail_zone(&mut self, zone: DetailZone) {
        self.detail_zone = zone;
    }

    pub fn set_detail_source(&mut self, index: usize) {
        self.detail_source = index;
    }

    pub fn set_detail_episode(&mut self, index: usize) {
        self.detail_episode = index;
    }

    /// Resets the sheet focus the first time a different title opens (Play is focused first;
    /// a series starts on its first regular episode rather than a season-0 special).
    pub fn ensure_detail(&mut self, kind: &str, id: &str, first_regular_episode: usize) {
        let key = (kind.to_owned(), id.to_owned());
        if self.detail_key.as_ref() != Some(&key) {
            self.detail_key = Some(key);
            self.detail_zone = DetailZone::Play;
            self.detail_source = 0;
            self.detail_episode = first_regular_episode;
        }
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
        active || final_frame
    }

    fn upload_pending(&mut self) {
        if self.valley == 0 {
            let tex = textures();
            self.valley = tex.valley;
            self.dissolve = tex.dissolve;
        }
        let mut new_plates: Vec<(String, u32, u32)> = Vec::new();
        let mut new_skies: Vec<(String, u32)> = Vec::new();
        {
            let store = lock_art();
            for (id, art) in &store.plates {
                if self.plates.contains_key(id) {
                    continue;
                }
                let full = upload_nearest(&art.full, PLATE_W_IMG as u32, PLATE_H_IMG as u32);
                let rest = upload_nearest(&art.rest, PLATE_W_IMG as u32, PLATE_H_IMG as u32);
                new_plates.push((id.clone(), full, rest));
            }
            for (id, sky) in &store.skies {
                if self.skies.contains_key(id) {
                    continue;
                }
                new_skies.push((id.clone(), upload_nearest(sky, SKY_W as u32, SKY_H as u32)));
            }
        }
        for (id, full, rest) in new_plates {
            self.plates.insert(id, PlateTextures { full, rest });
        }
        for (id, tex) in new_skies {
            self.skies.insert(id, tex);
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

/// Playback controls overlay (drawn on the app surface over the hardware video plane): a
/// Lamplight glass bar with ±10 s / +30 s and play-pause, focused in the dynamic accent.
#[allow(dead_code, clippy::too_many_arguments)]
fn draw_controls_legacy(
    p: Painter,
    paused: bool,
    focus: usize,
    position_ms: Option<i64>,
    note: Option<&str>,
) {
    let bar = Rect::new(MARGIN, 888.0, CONTENT_W, 152.0);
    glass(p, bar, 36.0, true, None);
    p.rring(bar, 36.0, 1.6, with_alpha(CREAM, 0.22));

    // Elapsed clock on the left.
    let elapsed = position_ms.unwrap_or(0).max(0);
    let secs = (elapsed / 1000) as u32;
    let clock = format!("{:02}:{:02}", secs / 60, secs % 60);
    text_vcenter(p, &clock, MARGIN + 48.0, 964.0, 44, CREAM, 0, FACE_BOLD);
    text_vcenter(
        p,
        if paused { "Paused" } else { "Playing" },
        MARGIN + 50.0,
        1004.0,
        23,
        SAND,
        0,
        FACE_MED,
    );

    // Three controls, middle one larger.
    let controls = [
        (Rect::new(760.0, 940.0, 180.0, 64.0), "−10s", 28),
        (
            Rect::new(966.0, 932.0, 208.0, 80.0),
            if paused { "Play" } else { "Pause" },
            32,
        ),
        (Rect::new(1200.0, 940.0, 180.0, 64.0), "+30s", 28),
    ];
    for (i, (r, label, size)) in controls.iter().enumerate() {
        let focused = i == focus;
        if focused {
            p.rect(*r, 36.0, fire(), fire(), 0.0);
            p.rring(*r, 36.0, 2.0, with_alpha(CREAM, 0.32));
            text_vcenter(
                p,
                label,
                r.x + r.w * 0.5,
                r.y + r.h * 0.5,
                *size,
                INK,
                1,
                FACE_BOLD,
            );
        } else {
            p.rect(
                *r,
                36.0,
                [1.0, 0.94, 0.86, 0.10],
                [1.0, 0.94, 0.86, 0.06],
                0.0,
            );
            p.rring(*r, 36.0, 1.5, with_alpha(CREAM, 0.30));
            text_vcenter(
                p,
                label,
                r.x + r.w * 0.5,
                r.y + r.h * 0.5,
                *size,
                CREAM,
                1,
                FACE_BOLD,
            );
        }
    }

    if let Some(note) = note {
        text_vcenter(
            p,
            note,
            CONTENT_RIGHT - 48.0,
            964.0,
            26,
            fire(),
            2,
            FACE_BOLD,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Playback controls ("one line, one lamp, three keys", docs/PLAYBACK-CONTROLS-DESIGN.md)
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
fn fade_black(p: Painter, y0: f32, y1: f32, a0: f32, a1: f32, hdr: bool) {
    let adjust = |a: f32| {
        if a <= 0.0 {
            0.0
        } else if hdr {
            1.0 - (1.0 - a) * 0.60
        } else {
            a
        }
    };
    p.rect(
        Rect::new(0.0, y0, W, y1 - y0),
        0.0,
        [0.0, 0.0, 0.0, adjust(a0)],
        [0.0, 0.0, 0.0, adjust(a1)],
        0.0,
    );
}

#[cfg(feature = "wayland")]
fn controls_fade(p: Painter, mode: crate::controls::Mode, hdr: bool) {
    use crate::controls::Mode;
    match mode {
        Mode::Full | Mode::Scrub => {
            fade_black(p, 500.0, 640.0, 0.0, 0.24, hdr);
            fade_black(p, 640.0, 744.0, 0.24, 0.60, hdr);
            fade_black(p, 744.0, 880.0, 0.60, 0.78, hdr);
            fade_black(p, 880.0, 1080.0, 0.78, 0.88, hdr);
        }
        Mode::Peek => {
            fade_black(p, 740.0, 840.0, 0.0, 0.52, hdr);
            fade_black(p, 840.0, 900.0, 0.52, 0.72, hdr);
            fade_black(p, 900.0, 1080.0, 0.72, 0.84, hdr);
        }
        Mode::Settled => {
            fade_black(p, 790.0, 900.0, 0.0, 0.68, hdr);
            fade_black(p, 900.0, 1080.0, 0.68, 0.82, hdr);
        }
        Mode::Hidden => {}
    }
}

/// Video-side glass: tinted more strongly than page glass (no artwork carries colour here) and
/// with an outside-only shadow so the film shows through between panes.
#[cfg(feature = "wayland")]
fn video_glass(p: Painter, r: Rect, radius: f32, tint: [f32; 4], top_a: f32, bot_a: f32) {
    const RIM: [f32; 4] = [1.0, 0.94, 0.86, 1.0];
    p.shadow_outside(r, radius, 26.0, 10.0, [0.008, 0.02, 0.035, 0.42]);
    let tc = |k: f32| [tint[0] * k, tint[1] * k, tint[2] * k, 1.0];
    let top = mix([0.20, 0.12, 0.18, 1.0], tc(0.62), 0.42);
    let bot = mix([0.10, 0.06, 0.11, 1.0], tc(0.40), 0.36);
    p.rect(
        r,
        radius,
        [top[0], top[1], top[2], top_a],
        [bot[0], bot[1], bot[2], bot_a],
        0.0,
    );
    p.rring(r, radius, 1.6, with_alpha(RIM, 0.14));
    p.rect(
        Rect::new(r.x + 2.0, r.y + 1.0, r.w - 4.0, 1.6),
        1.0,
        with_alpha(RIM, 0.34),
        with_alpha(RIM, 0.0),
        0.0,
    );
}

#[cfg(feature = "wayland")]
fn draw_pill(p: Painter, cx: f32, cy: f32, half: f32, top: [f32; 4], bot: [f32; 4]) {
    p.rect(
        Rect::new(cx - half, cy - half, half * 2.0, half * 2.0),
        half,
        top,
        bot,
        0.0,
    );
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
fn audio_track_label(track: &nuvio_play_uri::uriprobe_drive::AudioTrack) -> String {
    let mut parts = Vec::new();
    let lang = language_name(track.language.as_deref());
    if !lang.is_empty() {
        parts.push(lang);
    }
    if let Some(codec) = &track.codec {
        parts.push(codec.to_ascii_uppercase());
    }
    let ch = channels_name(track.channels);
    if !ch.is_empty() {
        parts.push(ch.to_string());
    }
    if parts.is_empty() {
        "Audio track".to_string()
    } else {
        parts.join(" · ")
    }
}

#[cfg(feature = "wayland")]
fn subtitle_track_label(track: &nuvio_play_uri::uriprobe_drive::SubtitleTrack) -> String {
    let mut parts = Vec::new();
    if let Some(title) = track.title.as_deref().filter(|t| !t.trim().is_empty()) {
        let title = title.rsplit('/').next().unwrap_or(title).trim();
        let title = title.trim_end_matches(".srt").trim_end_matches(".ass");
        if !title.is_empty() && title.len() <= 28 {
            parts.push(title.to_string());
        }
    }
    let lang = language_name(track.language.as_deref());
    if !lang.is_empty() {
        parts.push(lang);
    }
    if let Some(codec) = &track.codec {
        let codec = codec.to_ascii_uppercase();
        if !codec.is_empty() && codec != "TEXT" {
            parts.push(codec);
        }
    }
    if parts.is_empty() {
        "Subtitle track".to_string()
    } else {
        parts.join(" · ")
    }
}

#[cfg(feature = "wayland")]
#[allow(clippy::too_many_arguments)]
fn transport_key(
    p: Painter,
    cx: f32,
    cy: f32,
    resting_half: f32,
    focused: bool,
    complete: bool,
    icon: nuvio_ui::icons::Icon,
    number: Option<&'static str>,
    paused_icon: Option<nuvio_ui::icons::Icon>,
) {
    let _ = paused_icon;
    let half = if focused {
        resting_half + 4.0
    } else {
        resting_half
    };
    let rim = [1.0, 0.94, 0.86, 1.0];
    if focused {
        p.shadow_outside(
            Rect::new(cx - half, cy - half, half * 2.0, half * 2.0),
            half,
            30.0,
            5.0,
            with_alpha(fire(), 0.36),
        );
        draw_pill(
            p,
            cx,
            cy,
            half,
            mix(fire(), [1.0, 1.0, 1.0, 1.0], 0.10),
            fire(),
        );
    } else {
        let a0 = if complete { 0.10 } else { 0.04 };
        let a1 = if complete { 0.06 } else { 0.03 };
        draw_pill(p, cx, cy, half, with_alpha(rim, a0), with_alpha(rim, a1));
    }
    let ink = if focused {
        INK
    } else if complete {
        CREAM
    } else {
        with_alpha(CREAM, 0.34)
    };
    let size = 54.0;
    nuvio_ui::icons::draw(
        p,
        icon,
        Rect::new(cx - size * 0.5, cy - size * 0.5, size, size),
        ink,
    );
    if let Some(num) = number {
        text_vcenter(p, num, cx, cy + 23.0, 22, ink, 1, FACE_BOLD);
    }
}

/// Draw the playback overlay for one frame. `view` is the Overlay snapshot.
#[cfg(feature = "wayland")]
#[allow(clippy::too_many_arguments)]
pub fn draw_controls(p: Painter, view: &crate::controls::ControlsView<'_>) {
    use crate::controls::{
        Mode, TrackKind, FOCUS_AUDIO, FOCUS_BACK10, FOCUS_FORWARD30, FOCUS_LINE, FOCUS_PLAY_PAUSE,
        FOCUS_SUBTITLES,
    };
    if view.mode == Mode::Hidden {
        return;
    }
    controls_fade(p, view.mode, view.hdr);
    let tint = view.tint;
    let rim = [1.0, 0.94, 0.86, 1.0];
    let mode = view.mode;
    let elapsed = view.elapsed_ms;
    let duration = view.duration_ms.filter(|d| *d > 0);
    let starting = view.starting;

    let settled = mode == Mode::Settled;
    let peek = mode == Mode::Peek || starting;
    let full = mode == Mode::Full;
    let scrub = mode == Mode::Scrub;

    // --- Fade-independent header (Title/Facts/Ends) -------------------------------------------
    if full {
        let (title, size) = fit_title(view.title, 56, FACE_BOLD, 1100.0);
        if !title.is_empty() {
            text_vcenter(p, &title, MARGIN, 774.0, size, CREAM, 0, FACE_BOLD);
        }
        if !view.facts.is_empty() {
            let facts = ellipsis_to_fit(view.facts, 28, FACE_MED, 1100.0);
            text_vcenter(p, &facts, MARGIN, 828.0, 28, SAND, 0, FACE_MED);
        }
    }
    if full || peek || settled {
        let y = if settled { 1000.0 } else { 828.0 };
        let clock_y = y;
        let clock = wall_after(0);
        let right = CONTENT_RIGHT;
        if settled {
            // times on y 1000 (below handled separately); header not repeated
        } else {
            if let Some(dur) = duration {
                if let Some(pos) = elapsed {
                    let rem = (dur - pos).max(0);
                    let ends = format!("Ends {}", wall_after(rem / 1000));
                    text_vcenter(p, &ends, right, y, 28, CREAM, 2, FACE_BOLD);
                    let ew = text_width(&ends, 28, FACE_BOLD);
                    text_vcenter(p, &clock, right - ew - 24.0, y, 28, SAND, 2, FACE_MED);
                } else {
                    text_vcenter(p, &clock, right, y, 28, SAND, 2, FACE_MED);
                }
            } else {
                text_vcenter(p, &clock, right, y, 28, SAND, 2, FACE_MED);
            }
            let _ = clock_y;
        }
    }

    // --- Timeline or tape ---------------------------------------------------------------------
    let line_y = if settled { 962.0 } else { 878.0 };
    let thick = if settled {
        6.0
    } else if scrub || full && view.focus == FOCUS_LINE {
        22.0
    } else {
        14.0
    };
    let x0 = MARGIN;
    let x1 = CONTENT_RIGHT;
    let width = x1 - x0;
    let cy = line_y;

    let pos = elapsed.unwrap_or(0).max(0);
    let frac = duration.map(|d| (pos as f32 / d as f32).clamp(0.0, 1.0));
    let highlight = (full && view.focus == FOCUS_LINE) || scrub;

    // Track
    p.shadow_outside(
        Rect::new(x0, cy - thick * 0.5, width, thick),
        thick * 0.5,
        14.0,
        3.0,
        [0.0, 0.0, 0.0, 0.40],
    );
    let tc = |k: f32| [tint[0] * k, tint[1] * k, tint[2] * k, 1.0];
    let track_top = mix([0.20, 0.12, 0.18, 1.0], tc(0.62), 0.42);
    let track_bot = mix([0.10, 0.06, 0.11, 1.0], tc(0.40), 0.36);
    p.rect(
        Rect::new(x0, cy - thick * 0.5, width, thick),
        thick * 0.5,
        [track_top[0], track_top[1], track_top[2], 0.86],
        [track_bot[0], track_bot[1], track_bot[2], 0.86],
        0.0,
    );
    p.rring(
        Rect::new(x0, cy - thick * 0.5, width, thick),
        thick * 0.5,
        1.4,
        with_alpha(rim, 0.24),
    );

    let tape = frac.is_none() && !settled && !starting;
    // Buffered band (only when both a length and a buffered end are known).
    if !tape {
        if let (Some(dur), Some(buffered)) = (duration, view.buffered_end_ms) {
            if dur > 0 && buffered > 0 {
                let frac_end = (buffered as f32 / dur as f32).clamp(0.0, 1.0);
                let band_w = width * frac_end;
                if band_w > 1.0 {
                    p.rect(
                        Rect::new(x0, cy - thick * 0.5, band_w, thick),
                        thick * 0.5,
                        with_alpha(CREAM, 0.26),
                        with_alpha(CREAM, 0.26),
                        0.0,
                    );
                }
            }
        }
    }

    let tape_lamp_x = (x0 + (pos as f32 / 1000.0)).min(960.0);
    let mut lamp_x = if tape {
        tape_lamp_x
    } else {
        let f = frac.unwrap_or_else(|| {
            elapsed
                .map(|p| (p as f32 / 7_200_000.0).clamp(0.0, 1.0))
                .unwrap_or(0.0)
        });
        x0 + width * f
    };

    if tape {
        // Unknown length: a tape of minute ticks runs beneath the lamp. The lamp starts at the
        // left edge (0:00 is on the left) and moves 1 px/s until it reaches the middle, then
        // stays there while the tape scrolls.
        let center_sec = pos as f32 / 1000.0;
        let clip_l = x0;
        let clip_r = x1;
        for minute in -20i64..=20 {
            let tick_ms = (pos / 60_000 + minute) * 60_000;
            if tick_ms < 0 {
                continue;
            }
            let tx = tape_lamp_x + (tick_ms as f32 - center_sec * 1000.0) / 1000.0;
            if tx < clip_l || tx > clip_r {
                continue;
            }
            let major = (tick_ms / 60_000) % 5 == 0;
            let h = if major { 16.0 } else { 8.0 };
            p.rect(
                Rect::new(tx - 1.5, cy - h * 0.5, 3.0, h),
                1.0,
                with_alpha(CREAM, 0.42),
                with_alpha(CREAM, 0.42),
                0.0,
            );
            if major && (tx < 700.0 || tx > 1220.0) {
                let label = fmt_clock(tick_ms);
                text_vcenter(
                    p,
                    &label,
                    tx,
                    914.0,
                    26,
                    with_alpha(SAND, 0.85),
                    1,
                    FACE_BOLD,
                );
            }
        }
        // Played stretch up to the lamp.
        let played_w = tape_lamp_x - x0;
        if played_w > 1.0 {
            p.clip(Rect::new(x0, cy - thick * 0.5, played_w, thick));
            p.grad4(
                Rect::new(x0, cy - thick * 0.5, width, thick),
                [
                    [1.0, 0.86, 0.69, 0.40],
                    [1.0, 0.88, 0.72, 0.55],
                    [1.0, 0.93, 0.84, 0.90],
                    [1.0, 0.95, 0.88, 0.94],
                ],
            );
            p.clip_clear();
        }
    } else if let Some(f) = frac {
        if f > 0.0 {
            let played_w = (width * f).max(thick);
            p.clip(Rect::new(x0, cy - thick * 0.5, played_w, thick));
            if highlight {
                // Lamp-side warm end on the played part.
                p.grad4(
                    Rect::new(x0, cy - thick * 0.5, width, thick),
                    [
                        [1.0, 0.86, 0.69, 0.42],
                        [1.0, 0.88, 0.72, 0.56],
                        mix([1.0, 0.93, 0.84, 0.90], fire(), 0.40),
                        mix([1.0, 0.95, 0.88, 0.94], fire(), 0.78),
                    ],
                );
            } else {
                p.grad4(
                    Rect::new(x0, cy - thick * 0.5, width, thick),
                    [
                        [1.0, 0.86, 0.69, 0.40],
                        [1.0, 0.88, 0.72, 0.55],
                        [1.0, 0.93, 0.84, 0.90],
                        [1.0, 0.95, 0.88, 0.94],
                    ],
                );
            }
            p.clip_clear();
        }
    }

    // Loading sweep: 280 px highlight travelling from playhead to the end, 1.4 s + 0.4 s rest.
    if view.loading && !settled {
        let phase = view.anim_ms % 1800;
        if phase < 1400 {
            let t = phase as f32 / 1400.0;
            let sweep_w = 280.0f32.min(width * 0.2);
            let sweep_x = x0 + (width - sweep_w) * t;
            p.clip(Rect::new(x0, cy - thick * 0.5, width, thick));
            p.rect(
                Rect::new(sweep_x, cy - thick * 0.5, sweep_w, thick),
                thick * 0.5,
                with_alpha(CREAM, 0.20),
                with_alpha(CREAM, 0.20),
                0.0,
            );
            p.rect(
                Rect::new(
                    sweep_x + sweep_w * 0.38,
                    cy - thick * 0.5,
                    sweep_w * 0.24,
                    thick,
                ),
                thick * 0.5,
                with_alpha(CREAM, 0.26),
                with_alpha(CREAM, 0.26),
                0.0,
            );
            p.clip_clear();
        }
    }

    // Scrub connector + notch at the real position.
    if scrub {
        if let (Some(dur), Some(real), Some(target)) = (duration, view.reported_ms, view.target_ms)
        {
            let real_x = x0 + width * (real as f32 / dur as f32).clamp(0.0, 1.0);
            let target_x = x0 + width * (target as f32 / dur as f32).clamp(0.0, 1.0);
            // Stretch between the old and new place.
            let (l, r) = if target_x >= real_x {
                (real_x, target_x)
            } else {
                (target_x, real_x)
            };
            if r - l > 1.0 {
                let col = if target_x >= real_x {
                    with_alpha(fire(), 0.62)
                } else {
                    with_alpha(mix([0.024, 0.014, 0.028, 1.0], fire(), 0.30), 0.86)
                };
                p.rect(Rect::new(l, cy - 4.0, r - l, 8.0), 4.0, col, col, 0.0);
            }
            // Notch at the real place.
            p.rect(
                Rect::new(real_x - 3.0, cy - 20.0, 6.0, 40.0),
                3.0,
                [0.024, 0.014, 0.028, 0.85],
                [0.024, 0.014, 0.028, 0.85],
                0.0,
            );
            p.rect(
                Rect::new(real_x - 2.0, cy - 17.0, 4.0, 34.0),
                2.0,
                CREAM,
                CREAM,
                0.0,
            );
            lamp_x = target_x;
        }
    }
    // Playhead / lamp.
    let lamp = highlight || scrub || (peek && view.target_ms.is_some());
    if settled {
        draw_pill(
            p,
            lamp_x,
            cy,
            6.0,
            with_alpha([0.024, 0.014, 0.028, 1.0], 0.92),
            with_alpha([0.024, 0.014, 0.028, 1.0], 0.92),
        );
    } else if lamp {
        p.shadow_outside(
            Rect::new(lamp_x - 25.0, cy - 25.0, 50.0, 50.0),
            25.0,
            34.0,
            0.0,
            with_alpha(fire(), 0.46),
        );
        draw_pill(
            p,
            lamp_x,
            cy,
            25.0,
            with_alpha([0.024, 0.014, 0.028, 1.0], 0.92),
            with_alpha([0.024, 0.014, 0.028, 1.0], 0.92),
        );
        draw_pill(p, lamp_x, cy, 19.0, fire(), fire());
        draw_pill(
            p,
            lamp_x,
            cy,
            7.0,
            [1.0, 0.95, 0.82, 1.0],
            [1.0, 0.95, 0.82, 1.0],
        );
    } else {
        draw_pill(
            p,
            lamp_x,
            cy,
            16.0,
            with_alpha([0.024, 0.014, 0.028, 1.0], 0.92),
            with_alpha([0.024, 0.014, 0.028, 1.0], 0.92),
        );
        draw_pill(p, lamp_x, cy, 11.0, CREAM, CREAM);
    }

    // --- Times --------------------------------------------------------------------------------
    if settled {
        if let (Some(pos), Some(dur)) = (elapsed, duration) {
            text_vcenter(p, &fmt_clock(pos), MARGIN, 1000.0, 26, SAND, 0, FACE_BOLD);
            let left = format!("{} left", fmt_clock(dur - pos));
            text_vcenter(p, &left, CONTENT_RIGHT, 1000.0, 26, SAND, 2, FACE_MED);
        }
    } else if tape {
        // Elapsed sits above the lamp; no invented "left" time.
        if let Some(pos) = elapsed {
            text_vcenter(
                p,
                &fmt_clock(pos),
                tape_lamp_x.max(180.0),
                826.0,
                38,
                CREAM,
                1,
                FACE_BOLD,
            );
        }
    } else if !starting {
        if let Some(pos) = elapsed {
            text_vcenter(p, &fmt_clock(pos), MARGIN, 914.0, 30, CREAM, 0, FACE_BOLD);
        }
        if let (Some(pos), Some(dur)) = (elapsed, duration) {
            let left = format!("{} left", fmt_clock(dur - pos));
            text_vcenter(p, &left, CONTENT_RIGHT, 914.0, 30, SAND, 2, FACE_MED);
        }
    }

    // --- Status (Full / Paused / Loading / Errors) -------------------------------------------
    if view.loading && !starting && !settled {
        let label = match view.buffer_percent {
            Some(percent) => format!("Loading {percent}%"),
            None => "Loading".to_string(),
        };
        text_vcenter(p, &label, MARGIN, 972.0, 28, CREAM, 0, FACE_BOLD);
    }
    if full || settled {
        let status_y = if settled { 918.0 } else { 972.0 };
        if view.loading && !starting && !settled {
            // Already drawn above.
        } else if let Some(note) = view.note.filter(|n| !n.is_empty()) {
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Alert,
                Rect::new(MARGIN, status_y - 17.0, 34.0, 34.0),
                CREAM,
            );
            text_vcenter(p, note, MARGIN + 48.0, status_y, 28, CREAM, 0, FACE_BOLD);
        } else if starting {
            text_vcenter(p, "Starting", MARGIN, status_y, 28, SAND, 0, FACE_MED);
        } else if view.paused || settled {
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Pause,
                Rect::new(MARGIN, status_y - 17.0, 34.0, 34.0),
                CREAM,
            );
            text_vcenter(
                p,
                "Paused",
                MARGIN + 48.0,
                status_y,
                28,
                CREAM,
                0,
                FACE_BOLD,
            );
            if settled && !view.title.is_empty() {
                text_vcenter(
                    p,
                    view.title,
                    MARGIN + 48.0 + 112.0,
                    status_y,
                    28,
                    SAND,
                    0,
                    FACE_MED,
                );
            }
        } else if full {
            nuvio_ui::icons::draw(
                p,
                nuvio_ui::icons::Icon::Play,
                Rect::new(MARGIN, status_y - 17.0, 34.0, 34.0),
                CREAM,
            );
            text_vcenter(
                p,
                "Playing",
                MARGIN + 48.0,
                status_y,
                28,
                CREAM,
                0,
                FACE_BOLD,
            );
        }
    }

    // --- Transport capsule (Full only, not starting) ------------------------------------------
    if full && !starting {
        let capsule = Rect::new(776.0, 908.0, 368.0, 120.0);
        video_glass(p, capsule, 60.0, tint, 0.80, 0.88);
        let cyk = 968.0;
        // Back 10
        let back_focus = view.focus == FOCUS_BACK10;
        transport_key(
            p,
            capsule.x + 60.0,
            cyk,
            40.0,
            back_focus,
            true,
            nuvio_ui::icons::Icon::SkipBack,
            Some("10"),
            None,
        );
        // Play / Pause
        let play_focus = view.focus == FOCUS_PLAY_PAUSE;
        let play_icon = if view.paused {
            nuvio_ui::icons::Icon::Play
        } else {
            nuvio_ui::icons::Icon::Pause
        };
        if play_focus {
            // Focused Play/Pause is larger and always Fire; the line keeps its own lamp.
            let half = 50.0;
            p.shadow_outside(
                Rect::new(960.0 - half, cyk - half, half * 2.0, half * 2.0),
                half,
                30.0,
                5.0,
                with_alpha(fire(), 0.36),
            );
            draw_pill(
                p,
                960.0,
                cyk,
                half,
                mix(fire(), [1.0, 1.0, 1.0, 1.0], 0.10),
                fire(),
            );
            nuvio_ui::icons::draw(
                p,
                play_icon,
                Rect::new(960.0 - 29.0, cyk - 28.0, 58.0, 56.0),
                INK,
            );
        } else {
            let half = 43.0;
            draw_pill(
                p,
                960.0,
                cyk,
                half,
                with_alpha(rim, 0.17),
                with_alpha(rim, 0.11),
            );
            nuvio_ui::icons::draw(
                p,
                play_icon,
                Rect::new(960.0 - 26.0, cyk - 25.0, 52.0, 50.0),
                CREAM,
            );
        }
        // Forward 30
        let fwd_focus = view.focus == FOCUS_FORWARD30;
        transport_key(
            p,
            capsule.x + 308.0,
            cyk,
            40.0,
            fwd_focus,
            true,
            nuvio_ui::icons::Icon::SkipForward,
            Some("30"),
            None,
        );
    }

    // --- Track buttons (Full) and picker panel -----------------------------------------------
    if full && !starting {
        let audio_lit = !view.audio_tracks.is_empty();
        let subs_lit = !view.subtitle_tracks.is_empty();
        let audio_text = match view.selected_audio.and_then(|i| view.audio_tracks.get(i)) {
            Some(track) => format!("Audio · {}", audio_track_label(track)),
            None => "Audio".to_string(),
        };
        let sub_text = if !view.subtitles_enabled {
            "Subtitles · Off".to_string()
        } else if let Some(track) = view
            .selected_subtitle
            .and_then(|i| view.subtitle_tracks.get(i))
        {
            format!("Subtitles · {}", subtitle_track_label(track))
        } else {
            "Subtitles · On".to_string()
        };
        let audio_focused = view.focus == FOCUS_AUDIO;
        let sub_focused = view.focus == FOCUS_SUBTITLES;
        let mut audio_rect = Rect::new(1664.0, 936.0, 72.0, 72.0);
        let mut sub_rect = Rect::new(1752.0, 936.0, 72.0, 72.0);
        if sub_focused {
            sub_rect = Rect::new(1824.0 - 288.0, 936.0, 288.0, 72.0);
            audio_rect = Rect::new(sub_rect.x - 16.0 - 72.0, 936.0, 72.0, 72.0);
        } else if audio_focused {
            audio_rect = Rect::new(1736.0 - 288.0, 936.0, 288.0, 72.0);
        }
        for (rect, focused, icon, text, available) in [
            (
                audio_rect,
                audio_focused,
                nuvio_ui::icons::Icon::Audio,
                audio_text.as_str(),
                audio_lit,
            ),
            (
                sub_rect,
                sub_focused,
                nuvio_ui::icons::Icon::Cc,
                sub_text.as_str(),
                subs_lit || view.subtitles_enabled,
            ),
        ] {
            if focused {
                p.shadow_outside(rect, 24.0, 24.0, 4.0, with_alpha(fire(), 0.32));
                p.rect(
                    rect,
                    24.0,
                    mix(fire(), [1.0, 1.0, 1.0, 1.0], 0.10),
                    fire(),
                    0.0,
                );
                nuvio_ui::icons::draw(
                    p,
                    icon,
                    Rect::new(rect.x + 22.0, rect.y + 18.0, 36.0, 36.0),
                    INK,
                );
                let label = ellipsis_to_fit(text, 28, FACE_BOLD, rect.w - 88.0);
                text_vcenter(
                    p,
                    &label,
                    rect.x + 74.0,
                    rect.y + 36.0,
                    28,
                    INK,
                    0,
                    FACE_BOLD,
                );
            } else {
                let alpha = if available { 1.0 } else { 0.34 };
                p.rect(
                    rect,
                    24.0,
                    with_alpha(rim, 0.10 * alpha),
                    with_alpha(rim, 0.06 * alpha),
                    0.0,
                );
                p.rring(rect, 24.0, 1.2, with_alpha(rim, 0.10));
                nuvio_ui::icons::draw(
                    p,
                    icon,
                    Rect::new(rect.x + 18.0, rect.y + 18.0, 36.0, 36.0),
                    with_alpha(CREAM, alpha),
                );
            }
        }
        if let Some((kind, focus)) = view.picker {
            let rows: Vec<String> = match kind {
                TrackKind::Audio => view.audio_tracks.iter().map(audio_track_label).collect(),
                TrackKind::Subtitles => std::iter::once("Off".to_string())
                    .chain(view.subtitle_tracks.iter().map(subtitle_track_label))
                    .collect(),
            };
            let selected = match kind {
                TrackKind::Audio => view.selected_audio,
                TrackKind::Subtitles => {
                    if view.subtitles_enabled {
                        Some(view.selected_subtitle.map(|i| i + 1).unwrap_or(0))
                    } else {
                        Some(0)
                    }
                }
            };
            let max_visible = 8usize;
            let first = focus.saturating_sub(max_visible.saturating_sub(1));
            let shown = rows.len().saturating_sub(first).min(max_visible);
            let row_h = 66.0;
            let panel_w = 700.0;
            let panel_h = 96.0 + shown as f32 * row_h;
            let px = 1824.0 - panel_w;
            let py = (836.0 - panel_h).max(150.0);
            let panel = Rect::new(px, py, panel_w, panel_h);
            // Tint the picker glass toward the title's colour like the transport capsule.
            p.shadow_outside(panel, 30.0, 26.0, 8.0, [0.0, 0.0, 0.0, 0.35]);
            let tc = |k: f32| [tint[0] * k, tint[1] * k, tint[2] * k, 1.0];
            let top = mix([0.20, 0.12, 0.18, 1.0], tc(0.62), 0.34);
            let bot = mix([0.10, 0.06, 0.11, 1.0], tc(0.40), 0.28);
            p.rect(
                panel,
                30.0,
                [top[0], top[1], top[2], 0.94],
                [bot[0], bot[1], bot[2], 0.96],
                0.0,
            );
            p.rring(panel, 30.0, 1.4, with_alpha(rim, 0.20));
            let heading = match kind {
                TrackKind::Audio => "Audio track",
                TrackKind::Subtitles => "Subtitles",
            };
            text_vcenter(p, heading, px + 30.0, py + 44.0, 26, SAND, 0, FACE_MED);
            for offset in 0..shown {
                let index = first + offset;
                let Some(label) = rows.get(index) else {
                    continue;
                };
                let row_y = py + 80.0 + offset as f32 * row_h;
                let row = Rect::new(px + 18.0, row_y, panel_w - 36.0, 56.0);
                let mut text = label.clone();
                if selected == Some(index) {
                    text.push_str("  ·  Current");
                }
                let text = ellipsis_to_fit(&text, 28, FACE_BOLD, row.w - 36.0);
                if index == focus {
                    p.rect(row, 18.0, fire(), fire(), 0.0);
                    text_vcenter(p, &text, row.x + 20.0, row_y + 28.0, 28, INK, 0, FACE_BOLD);
                } else {
                    text_vcenter(p, &text, row.x + 20.0, row_y + 28.0, 28, CREAM, 0, FACE_MED);
                }
            }
        }
    }

    // --- Scrub hints and time plate -----------------------------------------------------------
    if scrub {
        // Plate above the lamp with new time and change.
        if let (Some(target), Some(dur)) = (view.target_ms, duration) {
            let total_text = fmt_clock(target);
            let real = view.reported_ms.unwrap_or(target);
            let delta = target - real;
            let _ = dur;
            let change = if delta != 0 {
                Some(fmt_clock_delta(delta))
            } else {
                None
            };
            let tw = text_width(&total_text, 46, FACE_BOLD);
            let cw = change
                .as_ref()
                .map(|c| text_width(c, 28, FACE_BOLD) + 18.0)
                .unwrap_or(0.0);
            let plate_w = (tw + cw + 62.0).max(160.0);
            let px = (lamp_x - plate_w * 0.5).clamp(MARGIN, CONTENT_RIGHT - plate_w);
            let plate = Rect::new(px, 760.0, plate_w, 78.0);
            video_glass(p, plate, 28.0, tint, 0.92, 0.95);
            text_vcenter(
                p,
                &total_text,
                plate.x + 31.0,
                799.0,
                46,
                CREAM,
                0,
                FACE_BOLD,
            );
            if let Some(change) = change {
                text_vcenter(
                    p,
                    &change,
                    plate.x + 31.0 + tw + 18.0,
                    799.0,
                    28,
                    SAND,
                    0,
                    FACE_BOLD,
                );
            }
        }
        // Hints centred on 960, y 978.
        let hint_y = 990.0;
        let parts: [(&str, bool); 4] = [
            ("OK", true),
            (" Jump here", false),
            ("Back", true),
            (" Stay", false),
        ];
        let sizes = [28, 28, 28, 28];
        let total: f32 = parts
            .iter()
            .enumerate()
            .map(|(i, (s, _))| {
                text_width(s, sizes[i], if parts[i].1 { FACE_BOLD } else { FACE_MED })
            })
            .sum::<f32>()
            + 64.0;
        let mut x = 960.0 - total * 0.5;
        for (i, (text_part, bold)) in parts.iter().enumerate() {
            let face = if *bold { FACE_BOLD } else { FACE_MED };
            let col = if *bold { CREAM } else { SAND };
            text_vcenter(p, text_part, x, hint_y, 28, col, 0, face);
            x += text_width(text_part, 28, face) + if i == 1 { 48.0 } else { 0.0 };
        }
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
    if let Some(tex) = state.plates.get(&focused_id(shared, state)) {
        p.tex(tex.full, poster, 28.0, [1.0, 1.0, 1.0, 1.0]);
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
        if let Some(tex) = state.plates.get(&item.id) {
            p.tex(tex.rest, rect, 24.0, [1.0, 1.0, 1.0, 1.0]);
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

/// Lamplight Search: glass query field, live Cinemeta results with an open card, and either the
/// D-pad grid (desktop simulator) or the webOS on-screen keyboard hint (TV build shows the real
/// `text_model` panel).
pub fn draw_search(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    focus: Option<u32>,
    use_osk: bool,
) {
    state.upload_pending();
    let (query, preedit, loading, error, results, text_mode) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.search_query.clone(),
            model.search_preedit.clone(),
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
    if query.is_empty() && preedit.is_empty() {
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
        let mut caret_x = qx + shown_w;
        if !preedit.is_empty() {
            let composing = ellipsis_to_fit(&preedit, 42, FACE_MED, 1300.0 - shown_w);
            let composing_w = text_width(&composing, 42, FACE_MED);
            text_vcenter(p, &composing, caret_x, 182.0, 42, SAND, 0, FACE_MED);
            p.rect(
                Rect::new(caret_x, 204.0, composing_w, 2.0),
                1.0,
                fire(),
                fire(),
                0.0,
            );
            caret_x += composing_w;
        }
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

    // TV: while the compositor keyboard panel is up, hide the result artwork and controls so
    // the keyboard never overlaps content; closing it (Back) reveals the live results.
    if use_osk && torbox_ui::osk_panel_shown() {
        let msg = if query.is_empty() {
            "Use the TV keyboard to type  ·  Back closes it"
        } else {
            "Type on the TV keyboard  ·  Back closes it and shows results"
        };
        text_vcenter(p, msg, MARGIN, 264.0, 28, SAND, 0, FACE_MED);
        return;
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
            if let Some(tex) = state.plates.get(&item.id) {
                p.tex(tex.full, poster, 28.0, [1.0, 1.0, 1.0, 1.0]);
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
                    if let Some(tex) = state.plates.get(&other.id) {
                        p.tex(tex.rest, rect, 24.0, [1.0, 1.0, 1.0, 1.0]);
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

    if use_osk {
        // TV build with the keyboard closed: the results above are live and selectable.
        text_vcenter(
            p,
            "Press OK on a result  ·  Back returns Home",
            96.0,
            640.0,
            28,
            SAND,
            0,
            FACE_MED,
        );
        return;
    }

    // Simulator: D-pad letter grid in a glass sheet.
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

fn episode_label(video: &nuvio_data::Video) -> String {
    format!(
        "S{} E{}",
        video.season.unwrap_or(1),
        video.episode.unwrap_or(0)
    )
}

/// Lamplight Detail: hero picture above a glass sheet, title/facts/synopsis and a Play button
/// beside readable sources; series also get an episode strip. Play is focused first and sources
/// update when a series episode is selected.
#[allow(clippy::too_many_arguments)]
pub fn draw_detail(
    p: Painter,
    shared: &Shared,
    state: &mut State,
    active: usize,
    bar_focus: Option<usize>,
) {
    state.upload_pending();
    let (
        loading,
        error,
        meta,
        streams,
        stream_loading,
        stream_error,
        stream_title,
        kind,
        play_note,
        play_error,
    ) = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            model.detail.loading,
            model.detail.error.clone(),
            model.detail.meta.clone(),
            model.detail.streams.clone(),
            model.detail.stream_loading,
            model.detail.stream_error.clone(),
            model.detail.stream_title.clone(),
            model.detail.kind.clone(),
            model.stream_note.clone(),
            model.stream_error.clone(),
        )
    };
    if meta.is_none() {
        let msg = if loading {
            "Loading title…".to_string()
        } else if let Some(err) = error {
            err
        } else {
            "Nothing to show".to_string()
        };
        text_vcenter(p, &msg, W * 0.5, 360.0, 36, SAND, 1, FACE_MED);
        return;
    }
    let meta = meta.expect("checked above");
    let first_regular = meta
        .videos
        .iter()
        .position(|video| video.season.unwrap_or(0) >= 1 && video.episode.unwrap_or(0) >= 1)
        .unwrap_or(0);
    state.ensure_detail(&kind, &meta.id, first_regular);
    queue_detail_art(shared, &meta);

    // Redesigned hero: the title's backdrop fills the top half of the screen from the top edge
    // (behind the glass bar, like the valley on Home), cropped from the source top with its
    // aspect preserved (1920 wide x 540 tall -> v 0..0.5 of a 16:9 image), and dissolving
    // through blue noise into the valley ground where the glass sheet starts.
    if let Some(&tex) = state.skies.get(&meta.id) {
        p.tex_uv(
            tex,
            [0.0, 0.08, 1.0, 0.524],
            Rect::new(0.0, 0.0, W, 564.0),
            0.0,
            [1.0, 1.0, 1.0, 1.0],
        );
        if state.dissolve != 0 {
            p.tex(
                state.dissolve,
                Rect::new(0.0, 446.0, W, 118.0),
                0.0,
                [1.0, 1.0, 1.0, 1.0],
            );
        }
    }
    // The hero was painted over the top bar; redraw the bar above it.
    top_bar(p, active, bar_focus);

    // Glass sheet.
    let sheet = Rect::new(96.0, 540.0, 1728.0, 480.0);
    glass(p, sheet, 32.0, true, None);
    p.rring(sheet, 32.0, 1.5, with_alpha(CREAM, 0.20));

    // Title and facts.
    let left = MARGIN + 40.0;
    let (title, size) = fit_title(&meta.name, 56, FACE_BOLD, 900.0);
    text_vcenter(p, &title, left, 584.0, size, CREAM, 0, FACE_BOLD);
    let year = meta
        .released
        .as_deref()
        .unwrap_or("")
        .chars()
        .take(4)
        .collect::<String>();
    let genres = meta
        .genres
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let mut facts = Vec::new();
    if !year.is_empty() {
        facts.push(year);
    }
    if !genres.is_empty() {
        facts.push(genres);
    }
    let runtime_mins = meta.runtime.as_deref().and_then(parse_runtime_minutes);
    if let Some(mins) = runtime_mins {
        facts.push(runtime_label(mins));
        if let Some(ends) = ends_text(mins) {
            facts.push(ends);
        }
    }
    if let Some(rating) = meta.imdb_rating.as_deref().filter(|v| !v.is_empty()) {
        facts.push(format!("IMDb {rating}"));
    }
    let facts_line = ellipsis_to_fit(&facts.join("  ·  "), 25, FACE_MED, 936.0);
    text_vcenter(p, &facts_line, left, 632.0, 25, SAND, 0, FACE_MED);

    let is_series = kind == "series" || meta.kind == "series";
    if is_series && !meta.videos.is_empty() {
        let selected_episode = state.detail_episode.min(meta.videos.len() - 1);
        state.detail_episode = selected_episode;
        let start = selected_episode.saturating_sub(1);
        let zone_eps = state.detail_zone == DetailZone::Episodes;
        for slot in 0..3usize {
            let idx = start + slot;
            let Some(video) = meta.videos.get(idx) else {
                break;
            };
            let r = Rect::new(left + slot as f32 * 318.0, 664.0, 300.0, 92.0);
            let active = idx == selected_episode;
            if zone_eps && active {
                p.rect(r, 20.0, fire(), fire(), 0.0);
            } else {
                p.rect_rimmed_w(
                    r,
                    20.0,
                    [1.0, 0.94, 0.86, 0.09],
                    [1.0, 0.94, 0.86, 0.05],
                    with_alpha(CREAM, if active { 0.55 } else { 0.14 }),
                    1.2,
                    if active { 2.0 } else { 1.2 },
                );
            }
            let fg = if zone_eps && active { INK } else { CREAM };
            let sub = if zone_eps && active { INK } else { SAND };
            text_vcenter(
                p,
                &episode_label(video),
                r.x + 20.0,
                r.y + 28.0,
                22,
                fg,
                0,
                FACE_BOLD,
            );
            let ep_name = video.display_title().unwrap_or("").to_string();
            let ep_name = ellipsis_to_fit(&ep_name, 22, FACE_MED, 260.0);
            text_vcenter(p, &ep_name, r.x + 20.0, r.y + 60.0, 22, sub, 0, FACE_MED);
        }
        if let Some(video) = meta.videos.get(selected_episode) {
            let ep_title = video.display_title().unwrap_or("").to_string();
            let heading = format!("{} · {}", episode_label(video), ep_title);
            let heading = ellipsis_to_fit(&heading, 27, FACE_BOLD, 936.0);
            text_vcenter(p, &heading, left, 792.0, 27, CREAM, 0, FACE_BOLD);
            let overview = video.overview.clone().unwrap_or_default();
            let lines = wrap_lines(&overview, 23, FACE_MED, 936.0, 2);
            for (i, line) in lines.iter().enumerate() {
                text_vcenter(
                    p,
                    line,
                    left,
                    824.0 + i as f32 * 28.0,
                    23,
                    SAND,
                    0,
                    FACE_MED,
                );
            }
        }
    } else {
        let synopsis = meta.description.clone().unwrap_or_default();
        let lines = wrap_lines(&synopsis, 25, FACE_MED, 936.0, 3);
        for (i, line) in lines.iter().enumerate() {
            text_vcenter(
                p,
                line,
                left,
                684.0 + i as f32 * 31.0,
                25,
                SAND,
                0,
                FACE_MED,
            );
        }
        let mut credits = Vec::new();
        if !meta.director.is_empty() {
            credits.push(format!("Director: {}", meta.director.join(", ")));
        }
        if !meta.cast.is_empty() {
            credits.push(format!(
                "Cast: {}",
                meta.cast
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !credits.is_empty() {
            let line = ellipsis_to_fit(&credits.join("  ·  "), 23, FACE_MED, 936.0);
            text_vcenter(p, &line, left, 790.0, 23, SAND, 0, FACE_MED);
        }
    }

    // Play button and the line describing what Play will use.
    let play = Rect::new(left, 930.0, 196.0, 64.0);
    let play_focused = state.detail_zone == DetailZone::Play;
    if play_focused {
        p.rect(play, 32.0, fire(), fire(), 0.0);
        p.rring(play, 32.0, 2.0, with_alpha(CREAM, 0.35));
        text_vcenter(
            p,
            "Play",
            play.x + play.w * 0.5,
            962.0,
            30,
            INK,
            1,
            FACE_BOLD,
        );
    } else {
        p.rect(
            play,
            32.0,
            [1.0, 0.94, 0.86, 0.10],
            [1.0, 0.94, 0.86, 0.06],
            0.0,
        );
        p.rring(play, 32.0, 1.6, with_alpha(CREAM, 0.45));
        text_vcenter(
            p,
            "Play",
            play.x + play.w * 0.5,
            962.0,
            30,
            CREAM,
            1,
            FACE_BOLD,
        );
    }
    let selected_source = state.detail_source.min(streams.len().saturating_sub(1));
    let (line1, line2) = if stream_loading {
        ("Finding sources…".to_string(), String::new())
    } else if let Some(err) = stream_error.as_deref() {
        if err.contains("No stream addon") {
            (
                "No stream addon set up".to_string(),
                "Open Settings to add one".to_string(),
            )
        } else if err.contains("No playable") {
            (
                "No sources yet".to_string(),
                "Press Play to search again".to_string(),
            )
        } else {
            (
                "Couldn't reach the stream addon".to_string(),
                "Press Play to try again".to_string(),
            )
        }
    } else if let Some(stream) = streams.get(selected_source) {
        let facts = torbox_ui::stream_facts(stream);
        let summary = facts.summary();
        (
            if summary.is_empty() {
                "Stream ready".to_string()
            } else {
                summary
            },
            if selected_source == 0 {
                "best match for this TV".to_string()
            } else {
                format!("source {}", selected_source + 1)
            },
        )
    } else {
        (
            "No sources yet".to_string(),
            "Press Play to search again".to_string(),
        )
    };
    let summary_x = play.x + play.w + 32.0;
    let summary_w = 1112.0 - 32.0 - summary_x;
    let line1 = ellipsis_to_fit(&line1, 26, FACE_BOLD, summary_w);
    text_vcenter(p, &line1, summary_x, 948.0, 26, CREAM, 0, FACE_BOLD);
    let second = play_error
        .clone()
        .or_else(|| play_note.clone())
        .unwrap_or_else(|| line2.clone());
    if !second.is_empty() {
        let second = ellipsis_to_fit(&second, 22, FACE_MED, summary_w);
        let color = if play_error.is_some() {
            [1.0, 0.56, 0.48, 1.0]
        } else {
            SAND
        };
        text_vcenter(p, &second, summary_x, 976.0, 22, color, 0, FACE_MED);
    }

    // Sources panel.
    let heading = match (is_series, stream_title.as_deref().filter(|s| !s.is_empty())) {
        (true, Some(label)) => format!("Sources  ·  {label}"),
        _ => "Sources".to_string(),
    };
    text_vcenter(p, &heading, 1112.0, 584.0, 30, CREAM, 0, FACE_BOLD);
    let count_text = if stream_loading {
        "finding…".to_string()
    } else if !streams.is_empty() {
        format!("{} found", streams.len())
    } else {
        String::new()
    };
    if !count_text.is_empty() {
        text_vcenter(p, &count_text, 1784.0, 584.0, 22, SAND, 2, FACE_MED);
    }
    if streams.is_empty() {
        let msg = if stream_loading {
            "Finding sources…".to_string()
        } else if let Some(err) = stream_error.as_deref() {
            ellipsis_to_fit(err, 26, FACE_MED, 672.0)
        } else {
            "No sources yet".to_string()
        };
        text_vcenter(p, &msg, 1112.0, 680.0, 26, SAND, 0, FACE_MED);
    } else {
        let start = if selected_source >= 5 {
            selected_source - 4
        } else {
            0
        };
        let zone_sources = state.detail_zone == DetailZone::Sources;
        for slot in 0..5usize {
            let idx = start + slot;
            let Some(stream) = streams.get(idx) else {
                break;
            };
            let r = Rect::new(1112.0, 614.0 + slot as f32 * 78.0, 672.0, 68.0);
            let focused = zone_sources && idx == selected_source;
            if focused {
                p.rect(r, 22.0, fire(), fire(), 0.0);
            } else {
                p.rect_rimmed_w(
                    r,
                    22.0,
                    [1.0, 0.94, 0.86, 0.085],
                    [1.0, 0.94, 0.86, 0.05],
                    with_alpha(CREAM, if idx == selected_source { 0.55 } else { 0.12 }),
                    1.1,
                    if idx == selected_source { 2.0 } else { 1.1 },
                );
            }
            let main = if focused { INK } else { CREAM };
            let rest = if focused { INK } else { SAND };
            let facts = torbox_ui::stream_facts(stream);
            text_vcenter(
                p,
                &facts.resolution,
                1136.0,
                r.y + 34.0,
                28,
                main,
                0,
                FACE_BOLD,
            );
            text_vcenter(p, &facts.hdr, 1308.0, r.y + 34.0, 24, rest, 0, FACE_MED);
            text_vcenter(p, &facts.audio, 1548.0, r.y + 34.0, 24, rest, 0, FACE_MED);
            text_vcenter(p, &facts.size, 1760.0, r.y + 34.0, 26, main, 2, FACE_BOLD);
        }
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
    let key = format!(
        "{}:{}:{}",
        kind,
        items.len(),
        items.first().map(|item| item.id.as_str()).unwrap_or("")
    );
    if state.catalog_key != key {
        state.catalog_key = key;
        queue_posters(shared.clone(), items.clone());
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
        if let Some(tex) = state.plates.get(&item.id) {
            p.tex(
                if focused { tex.full } else { tex.rest },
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
                if torbox_ui::stream_addon_base().is_some() {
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
                if torbox_ui::stream_addon_base().is_some() {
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
                if torbox_ui::stream_addon_base().is_some() {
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
            if torbox_ui::stream_addon_base().is_some() {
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
    let Some(&tex) = state.skies.get(&id) else {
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
        [0.0, 0.10, 1.0, 0.578],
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
