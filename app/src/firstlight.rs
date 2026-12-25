//! First Light Home slice: real Cinemeta artwork, Night Snow engravings, a pinned focus frame,
//! full-resolution blue-noise develop, and a sky that waits for rest and changes through black.

use crate::torbox_ui::Shared;
use nuvio_data::MetaPreview;
use nuvio_ui::{Painter, Rect};
use std::collections::{HashMap, HashSet};
use std::os::raw::{c_int, c_uint};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
const PLATE_W: f32 = 240.0;
const PLATE_H: f32 = 360.0;
const PLATE_TOP: f32 = 352.0;
const PLATE_BOTTOM: f32 = 712.0;
const PLATE_SPACING: f32 = 340.0;
const PLATE_CENTER_X: f32 = 960.0;

const CREAM: [f32; 4] = [0.957, 0.922, 0.867, 1.0];
const CREAM2: [f32; 4] = [0.796, 0.741, 0.675, 1.0];
const MUTED: [f32; 4] = [0.545, 0.498, 0.451, 1.0];
const FIRE: [f32; 4] = [1.0, 0.62, 0.239, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const PLACEHOLDER: [f32; 4] = [0.051, 0.059, 0.118, 1.0];

const TERRAIN_W: usize = 960;
const TERRAIN_H: usize = 540;
const TERRAIN_PAD: usize = 384;
const TERRAIN_TEX_W: usize = TERRAIN_W + 2 * TERRAIN_PAD;
const ART_W: usize = 120;
const ART_H: usize = 180;
const FULL_W: usize = 240;
const FULL_H: usize = 360;

// Snow palette (little-meridian-palettes.json); Night Snow is dimmed and cold.
const SNOW: [[u8; 3]; 6] = [
    [0x14, 0x18, 0x2D],
    [0x27, 0x2B, 0x45],
    [0x4A, 0x4F, 0x69],
    [0x7C, 0x81, 0x98],
    [0xB9, 0xBD, 0xCE],
    [0xEC, 0xEF, 0xFA],
];

fn scale(pal: [[u8; 3]; 6], f: f32) -> [[u8; 3]; 6] {
    let mut out = [[0u8; 3]; 6];
    for (i, c) in pal.iter().enumerate() {
        for k in 0..3 {
            out[i][k] = (c[k] as f32 * f).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn night_plate() -> [[u8; 3]; 6] {
    scale(SNOW, 0.70)
}

fn night_sky() -> [[u8; 3]; 6] {
    scale(SNOW, 0.62)
}

// ---------------------------------------------------------------------------------------------
// Blue noise / artwork generation (workers)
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

pub struct PlateArt {
    pub full: Vec<u8>,
    pub engrave: Vec<u8>,
}

#[derive(Default)]
struct ArtStore {
    plates: HashMap<String, PlateArt>,
    skies: HashMap<String, Vec<u8>>,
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

/// Queue poster artwork for the Home strip on a single worker (progressive, one at a time).
pub fn queue_posters(shared: Shared, items: Vec<MetaPreview>) {
    let jobs: Vec<(String, String)> = items
        .iter()
        .filter_map(|item| poster_url(item).map(|url| (item.id.clone(), url)))
        .collect();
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
                    Some(art) => {
                        store.plates.insert(id, art);
                    }
                    None => {
                        store.failed_plates.insert(id);
                    }
                }
            }
            crate::torbox_ui::notify_changed(&shared);
        }
    });
}

/// Queue the quiet engraved sky for one title.
pub fn queue_sky(shared: Shared, id: String, url: String) {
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
    thread::spawn(move || {
        let result = fetch_bytes(&url).and_then(|bytes| build_sky(&bytes));
        {
            let mut store = lock_art();
            store.pending_skies.remove(&id);
            match result {
                Some(sky) => {
                    store.skies.insert(id, sky);
                }
                None => {
                    store.failed_skies.insert(id);
                }
            }
        }
        crate::torbox_ui::notify_changed(&shared);
    });
}

/// Ask for the focused title's backdrop if it has not been requested yet.
pub fn request_sky_for_focus(shared: &Shared, focus: usize) {
    let item = {
        let model = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        model.home.items.get(focus).cloned()
    };
    if let Some(item) = item {
        queue_sky(shared.clone(), item.id.clone(), background_url(&item));
    }
}

fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    if !nuvio_net::net::global_init() || !nuvio_net::net::available() {
        return None;
    }
    let resp = nuvio_net::net::https_get_public_bounded(url, 6 * 1024 * 1024).ok()?;
    if !resp.ok() {
        return None;
    }
    Some(resp.body)
}

fn build_plate(bytes: &[u8]) -> Option<PlateArt> {
    let img = decode_rgba(bytes)?;
    let full = cover_resize(&img, FULL_W as u32, FULL_H as u32);
    let art = cover_resize(&img, ART_W as u32, ART_H as u32);
    let engrave = engrave(&art, ART_W, ART_H, 0.025, 0.95, &night_plate(), 17);
    Some(PlateArt { full, engrave })
}

fn build_sky(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = decode_rgba(bytes)?;
    let art = cover_resize(&img, TERRAIN_W as u32, TERRAIN_H as u32);
    let mut out = engrave(&art, TERRAIN_W, TERRAIN_H, 0.015, 0.36, &night_sky(), 0);
    // Cap average brightness per title so a bright source backdrop (e.g. I Play Rocky) is not
    // brighter than the rest of the quiet sky set.
    let pixels = TERRAIN_W * TERRAIN_H;
    let mut sum = 0.0f32;
    for i in 0..pixels {
        let r = out[i * 4] as f32;
        let g = out[i * 4 + 1] as f32;
        let b = out[i * 4 + 2] as f32;
        sum += 0.299 * r + 0.587 * g + 0.114 * b;
    }
    let avg = sum / pixels as f32;
    const CAP: f32 = 31.0;
    if avg > CAP {
        let factor = CAP / avg;
        for i in 0..pixels {
            for k in 0..3 {
                out[i * 4 + k] = (out[i * 4 + k] as f32 * factor).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Some(out)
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

fn luminance(rgba: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut lum = vec![0.0f32; w * h];
    for i in 0..w * h {
        let r = rgba[i * 4] as f32;
        let g = rgba[i * 4 + 1] as f32;
        let b = rgba[i * 4 + 2] as f32;
        lum[i] = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
    }
    // Unsharp local contrast (3x3 box blur) rescues faint poster titles before engraving.
    let mut blurred = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for dy in -1..=1isize {
                for dx in -1..=1isize {
                    let nx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let ny = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    sum += lum[ny * w + nx];
                }
            }
            blurred[y * w + x] = sum / 9.0;
        }
    }
    for i in 0..w * h {
        lum[i] = (lum[i] + 0.9 * (lum[i] - blurred[i])).clamp(0.0, 1.0);
    }
    lum
}

fn percentile(hist: &[usize; 256], total: usize, q: f32) -> f32 {
    let target = (total as f32 * q).ceil() as usize;
    let mut acc = 0usize;
    for (v, &count) in hist.iter().enumerate() {
        acc += count;
        if acc >= target {
            return v as f32 / 255.0;
        }
    }
    1.0
}

fn engrave(
    rgba: &[u8],
    w: usize,
    h: usize,
    floor: f32,
    span: f32,
    palette: &[[u8; 3]; 6],
    offset: usize,
) -> Vec<u8> {
    let lum = luminance(rgba, w, h);
    let mut hist = [0usize; 256];
    for &v in &lum {
        hist[((v * 255.0).round() as i32).clamp(0, 255) as usize] += 1;
    }
    let lo = percentile(&hist, w * h, 0.02);
    let hi = percentile(&hist, w * h, 0.98).max(lo + 0.08);
    let mut out = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let t = ((lum[y * w + x] - lo) / (hi - lo)).clamp(0.0, 1.0);
            let tone = floor + span * t;
            let grain = noise_at(x + offset, y + offset);
            let idx = ((tone * 5.0 + grain).floor() as i32).clamp(0, 5) as usize;
            let c = palette[idx];
            let i = (y * w + x) * 4;
            out[i] = c[0];
            out[i + 1] = c[1];
            out[i + 2] = c[2];
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Textures + frame state (main thread)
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

fn respec(tex: u32, rgba: &[u8], w: u32, h: u32) -> u32 {
    let tex = nuvio_gfx::gfx::upload_rgba(tex as c_uint, w as c_int, h as c_int, rgba.as_ptr());
    nearest(tex);
    tex
}

struct PlateTextures {
    full: u32,
    engrave: u32,
    develop: u32,
}

pub struct State {
    now_ms: u32,
    initialized: bool,
    focus: usize,
    prev_focus: usize,
    slide_from: f32,
    slide_to: f32,
    slide_start_ms: u32,
    develop_start_ms: u32,
    focus_changed_ms: u32,
    sky_shown: Option<String>,
    sky_target: Option<String>,
    /// 0 idle, 1 fading old sky out to black, 2 fading new sky in from black.
    sky_phase: u8,
    sky_phase_start_ms: u32,
    sky_alpha: f32,
    sky_recover_from: f32,
    was_animating: bool,
    plates: HashMap<String, PlateTextures>,
    skies: HashMap<String, u32>,
    terrain_tex: u32,
    scratch: Vec<u8>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            now_ms: 0,
            initialized: false,
            focus: 0,
            prev_focus: 0,
            slide_from: 0.0,
            slide_to: 0.0,
            slide_start_ms: 0,
            develop_start_ms: 0,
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
            terrain_tex: 0,
            scratch: vec![0u8; FULL_W * FULL_H * 4],
        }
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl State {
    pub fn now_ms(&self) -> u32 {
        self.now_ms
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    fn ensure_init(&mut self, len: usize) {
        if !self.initialized {
            self.initialized = true;
            self.focus = if len == 0 { 0 } else { 2.min(len - 1) };
            self.prev_focus = self.focus;
            self.slide_from = self.focus as f32;
            self.slide_to = self.focus as f32;
        }
        if len == 0 {
            self.focus = 0;
            self.prev_focus = 0;
        } else if self.focus >= len {
            self.focus = len - 1;
            self.prev_focus = self.focus;
            self.slide_to = self.focus as f32;
            self.slide_from = self.focus as f32;
        }
    }

    fn fpos(&self, now: u32) -> f32 {
        let t = now.wrapping_sub(self.slide_start_ms) as f32 / 160.0;
        let e = ease(t.clamp(0.0, 1.0));
        self.slide_from + (self.slide_to - self.slide_from) * e
    }

    fn develop_amount(&self, index: usize, now: u32) -> f32 {
        let elapsed = now.wrapping_sub(self.develop_start_ms) as f32;
        if index == self.focus {
            if self.prev_focus == self.focus {
                1.0
            } else {
                ease((elapsed / 220.0).clamp(0.0, 1.0))
            }
        } else if index == self.prev_focus {
            1.0 - ease((elapsed / 120.0).clamp(0.0, 1.0))
        } else {
            0.0
        }
    }

    pub fn move_focus(&mut self, delta: i32, len: usize, now: u32) -> bool {
        self.ensure_init(len);
        self.now_ms = now;
        if len == 0 {
            return false;
        }
        let next = (self.focus as i32 + delta).clamp(0, len as i32 - 1) as usize;
        if next == self.focus {
            return false;
        }
        let from = self.fpos(now);
        self.prev_focus = self.focus;
        self.focus = next;
        self.slide_from = from;
        self.slide_to = next as f32;
        self.slide_start_ms = now;
        self.develop_start_ms = now;
        self.focus_changed_ms = now;
        // A new move interrupts any sky transition: keep the current brightness and ramp back
        // to the settled sky instead of snapping to full (which flashed the sky).
        if self.sky_phase != 0 {
            self.sky_recover_from = self.sky_alpha;
            self.sky_phase = 3;
            self.sky_phase_start_ms = now;
        }
        true
    }

    fn animating(&self, now: u32) -> bool {
        let slide = now.wrapping_sub(self.slide_start_ms) < 160;
        let develop_new =
            self.prev_focus != self.focus && now.wrapping_sub(self.develop_start_ms) < 240;
        let develop_old =
            self.prev_focus != self.focus && now.wrapping_sub(self.develop_start_ms) < 140;
        slide || develop_new || develop_old || self.sky_phase != 0
    }

    pub fn tick(&mut self, now: u32, shared: &Shared) -> bool {
        self.now_ms = now;
        let (len, item) = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let len = model.home.items.len();
            let item = model
                .home
                .items
                .get(self.focus.min(len.saturating_sub(1)))
                .cloned();
            (len, item)
        };
        self.ensure_init(len);
        let Some(item) = item else {
            return false;
        };
        if self.sky_phase == 0 && self.sky_shown.as_deref() != Some(item.id.as_str()) {
            let rest = self.sky_shown.is_none() || now.wrapping_sub(self.focus_changed_ms) >= 300;
            if rest && sky_ready(&item.id) {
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
        let mut new_plates: Vec<(String, u32, u32, u32)> = Vec::new();
        let mut new_skies: Vec<(String, u32)> = Vec::new();
        {
            let store = lock_art();
            let zero = vec![0u8; FULL_W * FULL_H * 4];
            for (id, art) in &store.plates {
                if self.plates.contains_key(id) {
                    continue;
                }
                let full = upload_nearest(&art.full, FULL_W as u32, FULL_H as u32);
                let engrave = upload_nearest(&art.engrave, ART_W as u32, ART_H as u32);
                let develop = upload_nearest(&zero, FULL_W as u32, FULL_H as u32);
                new_plates.push((id.clone(), full, engrave, develop));
            }
            for (id, sky) in &store.skies {
                if self.skies.contains_key(id) {
                    continue;
                }
                let tex = upload_nearest(sky, TERRAIN_W as u32, TERRAIN_H as u32);
                new_skies.push((id.clone(), tex));
            }
        }
        for (id, full, engrave, develop) in new_plates {
            self.plates.insert(
                id,
                PlateTextures {
                    full,
                    engrave,
                    develop,
                },
            );
        }
        for (id, tex) in new_skies {
            self.skies.insert(id, tex);
        }
        if self.terrain_tex == 0 {
            let terrain = build_terrain_rgba();
            self.terrain_tex = upload_nearest(&terrain, TERRAIN_TEX_W as u32, TERRAIN_H as u32);
        }
    }

    fn compose_develop(&mut self, id: &str, progress: f32) -> Option<u32> {
        let develop_id = self.plates.get(id)?.develop;
        let (full, engrave) = {
            let store = lock_art();
            let art = store.plates.get(id)?;
            (art.full.clone(), art.engrave.clone())
        };
        let p = progress.clamp(0.0, 1.0);
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.resize(FULL_W * FULL_H * 4, 255);
        for y in 0..FULL_H {
            let ay = y / 2;
            for x in 0..FULL_W {
                let ax = x / 2;
                let choose_full = noise_at(ax + 7, ay + 3) < p;
                let dst = (y * FULL_W + x) * 4;
                let src = if choose_full {
                    (y * FULL_W + x) * 4
                } else {
                    (ay * ART_W + ax) * 4
                };
                let source = if choose_full { &full } else { &engrave };
                scratch[dst..dst + 3].copy_from_slice(&source[src..src + 3]);
                scratch[dst + 3] = 255;
            }
        }
        let tex = respec(develop_id, &scratch, FULL_W as u32, FULL_H as u32);
        self.scratch = scratch;
        if let Some(t) = self.plates.get_mut(id) {
            t.develop = tex;
        }
        Some(tex)
    }
}

fn ridge_y(local_x: f32) -> f32 {
    let u = ((local_x - 480.0).abs() / 480.0).powf(1.7).min(1.25);
    // A raised ridge shelf behind the plates (crest ~672px display, edges ~712px).
    336.0 + 20.0 * u + 2.5 * (local_x * 0.045).sin()
}

fn build_terrain_rgba() -> Vec<u8> {
    let mut out = vec![0u8; TERRAIN_TEX_W * TERRAIN_H * 4];
    let rim_f = scale(SNOW, 0.82)[3];
    let rim = [rim_f[0], rim_f[1], rim_f[2], 220u8];
    for x in 0..TERRAIN_TEX_W {
        let local = x as f32 - TERRAIN_PAD as f32;
        let ry = ridge_y(local);
        for y in 0..TERRAIN_H {
            let i = (y * TERRAIN_TEX_W + x) * 4;
            if (y as f32) >= ry {
                if (y as f32) < ry + 1.0 {
                    out[i..i + 4].copy_from_slice(&rim);
                } else {
                    out[i] = 0;
                    out[i + 1] = 0;
                    out[i + 2] = 0;
                    out[i + 3] = 255;
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Draw
// ---------------------------------------------------------------------------------------------

struct FocusView {
    title: String,
    meta: String,
    ids: Vec<String>,
}

fn view(shared: &Shared, focus: usize) -> Option<FocusView> {
    let model = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ids: Vec<String> = model.home.items.iter().map(|m| m.id.clone()).collect();
    let item = model
        .home
        .items
        .get(focus)
        .or_else(|| model.home.items.first())?;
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
    if !genres.is_empty() {
        parts.push(genres);
    }
    if let Some(mins) = item.runtime_minutes() {
        parts.push(format!("{}h {:02}m", mins / 60, mins % 60));
        if let Some(ends) = ends_text(mins) {
            parts.push(ends);
        }
    }
    Some(FocusView {
        title: item.name.to_uppercase(),
        meta: parts.join("   ·   "),
        ids,
    })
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

fn tracked_width(value: &str, size: i32, bold: i32, spacing: f32) -> f32 {
    let chars: Vec<char> = value.chars().collect();
    let mut total = 0.0;
    for (i, ch) in chars.iter().enumerate() {
        let mut buf = [0u8; 4];
        total += crate::look::text_width(ch.encode_utf8(&mut buf), size, bold);
        if i + 1 < chars.len() {
            total += spacing;
        }
    }
    total
}

fn draw_bar(p: Painter, active: &str) {
    p.rect(Rect::new(0.0, 0.0, W, 72.0), 0.0, BLACK, BLACK, 0.0);
    crate::look::tracked(p, "NUVIO", 72.0, 22.0, 30, CREAM, 0, 1, 7.0);
    let items = ["HOME", "MOVIES", "SERIES", "LIBRARY", "SEARCH", "SETTINGS"];
    let mut right = 1848.0f32;
    for label in items.iter().rev() {
        let w = tracked_width(label, 24, 1, 4.0);
        let col = if *label == active { CREAM } else { MUTED };
        crate::look::tracked(p, label, right, 26.0, 24, col, 2, 1, 4.0);
        if *label == active {
            p.rect(
                Rect::new(right - w, 58.0, 34.0, 3.0),
                0.0,
                CREAM,
                CREAM,
                0.0,
            );
        }
        right -= w + 36.0;
    }
}

fn draw_caption(p: Painter, view: &FocusView) {
    let mut size = 58i32;
    while crate::look::text_width(&view.title, size, 1) > 1600.0 && size > 40 {
        size -= 2;
    }
    crate::look::tracked(p, &view.title, 960.0, 800.0, size, CREAM, 1, 1, 3.0);
    if !view.meta.is_empty() {
        crate::look::tracked(p, &view.meta, 960.0, 880.0, 27, CREAM2, 1, 0, 1.0);
    }
    crate::look::tracked(
        p,
        "POPULAR MOVIES      DOWN: POPULAR SERIES",
        960.0,
        982.0,
        24,
        MUTED,
        1,
        0,
        2.0,
    );
}

pub fn draw(painter: Painter, shared: &Shared, state: &mut State, now: u32) {
    state.now_ms = now;
    state.upload_pending();
    let Some(v) = view(shared, state.focus) else {
        draw_bar(painter, "HOME");
        crate::look::text(
            painter,
            "Loading popular movies…",
            960.0,
            520.0,
            36,
            CREAM2,
            1,
            0,
        );
        return;
    };
    state.ensure_init(v.ids.len());
    draw_scene(painter, state, now, &v);
}

fn draw_scene(p: Painter, state: &mut State, now: u32, view: &FocusView) {
    p.rect(Rect::new(0.0, 0.0, W, H), 0.0, BLACK, BLACK, 0.0);

    // Sky (quiet Night Snow engraving); fades through black, never face-over-face.
    if let Some(tid) = state.sky_shown.clone() {
        if let Some(&tex) = state.skies.get(&tid) {
            let alpha = state.sky_alpha.clamp(0.0, 1.0);
            if alpha > 0.004 {
                p.tex(tex, Rect::new(0.0, 0.0, W, H), 0.0, [1.0, 1.0, 1.0, alpha]);
            }
        }
    }
    if state.terrain_tex != 0 {
        // Ridge slides with the strip in whole art pixels (slower parallax).
        let fpos = state.fpos(now);
        let shift_art = ((fpos - 2.0) * 36.0).round();
        let x = -(TERRAIN_PAD as f32 + shift_art) * 2.0;
        p.tex(
            state.terrain_tex,
            Rect::new(x, 0.0, (TERRAIN_TEX_W * 2) as f32, H),
            0.0,
            [1.0, 1.0, 1.0, 1.0],
        );
    }

    // Carousel strip: focus stays centred; only the strip slides.
    let fpos = state.fpos(now);
    for (i, tid) in view.ids.iter().enumerate() {
        let cx = PLATE_CENTER_X + (i as f32 - fpos) * PLATE_SPACING;
        let x = cx - PLATE_W * 0.5;
        if x + PLATE_W < 0.0 || x > W {
            continue;
        }
        let rect = Rect::new(x, PLATE_TOP, PLATE_W, PLATE_H);
        if let Some(tex) = state.plates.get(tid) {
            let (full, engrave, develop) = (tex.full, tex.engrave, tex.develop);
            let amount = state.develop_amount(i, now);
            if i == state.focus && amount > 0.001 {
                if amount >= 0.999 {
                    p.tex(full, rect, 0.0, [1.0, 1.0, 1.0, 1.0]);
                } else if let Some(dtex) = state.compose_develop(tid, amount) {
                    p.tex(dtex, rect, 0.0, [1.0, 1.0, 1.0, 1.0]);
                } else {
                    p.tex(engrave, rect, 0.0, [1.0, 1.0, 1.0, 1.0]);
                }
            } else if i == state.prev_focus && i != state.focus && amount > 0.001 {
                let dtex = state.compose_develop(tid, amount).unwrap_or(develop);
                p.tex(dtex, rect, 0.0, [1.0, 1.0, 1.0, 1.0]);
            } else {
                p.tex(engrave, rect, 0.0, [1.0, 1.0, 1.0, 1.0]);
            }
        } else {
            p.rect(rect, 0.0, PLACEHOLDER, PLACEHOLDER, 0.0);
        }
    }

    // Pinned focus frame at centre (constant height; never moves with the strip).
    let fx = PLATE_CENTER_X - PLATE_W * 0.5;
    let frame = Rect::new(fx - 9.0, PLATE_TOP - 9.0, PLATE_W + 18.0, PLATE_H + 18.0);
    let t = 4.0;
    for r in [
        Rect::new(frame.x, frame.y, frame.w, t),
        Rect::new(frame.x, frame.y + frame.h - t, frame.w, t),
        Rect::new(frame.x, frame.y, t, frame.h),
        Rect::new(frame.x + frame.w - t, frame.y, t, frame.h),
    ] {
        p.rect(r, 0.0, CREAM, CREAM, 0.0);
    }
    // Fire tick pinned under the focused plate.
    p.rect(
        Rect::new(PLATE_CENTER_X - 24.0, PLATE_BOTTOM + 10.0, 48.0, 4.0),
        0.0,
        FIRE,
        FIRE,
        0.0,
    );

    draw_bar(p, "HOME");
    draw_caption(p, view);
}
