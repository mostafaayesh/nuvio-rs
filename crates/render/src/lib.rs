//! Nuvio render layer: GPU texture residency, upload policy and render statistics.
//!
//! Born from the R2 step in `docs/RENDERING-RESEARCH.md`: the app's poster/backdrop/still/logo
//! GPU caches and their upload rules live here instead of inside `app/src/lamplight.rs`, so the
//! rendering policy is reusable and measurable. `nuvio_gfx` stays the low-level GLES2 backend.
//! This crate is safe Rust: all GL calls go through `nuvio_gfx`.

#![forbid(unsafe_code)]

use std::collections::HashMap;

/// Artwork sizes shared with the fetch/decode side.
pub const PLATE_W: u32 = 240;
pub const PLATE_H: u32 = 360;
pub const SKY_W: u32 = 1280;
pub const SKY_H: u32 = 720;
pub const STILL_W: u32 = 324;
pub const STILL_H: u32 = 182;

/// GPU texture budgets: 42 posters (a grid shows three rows, one texture each; rest graded
/// in-shader), 4 backdrops, 15 episode stills and 4 logos.
/// Least-recently-used entries are evicted first; the app re-queues them from its byte cache.
pub const MAX_PLATES: usize = 42;
pub const MAX_SKIES: usize = 4;
pub const MAX_STILLS: usize = 15;
pub const MAX_LOGOS: usize = 4;

struct PlateTextures {
    full: u32,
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
    live_bytes: u64,
}

/// Ids evicted by [`TextureCache::trim`]; the caller clears its "uploaded" bookkeeping for them
/// so a later visit re-queues the artwork from the byte cache.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Evictions {
    pub plates: Vec<String>,
    pub skies: Vec<String>,
    pub stills: Vec<String>,
    pub logos: Vec<String>,
}

/// Per-process renderer counters. `live_textures`/`live_texture_bytes` include every texture
/// uploaded through `nuvio_gfx`; `live_art_textures`/`live_art_texture_bytes` cover our artwork
/// sets (plates, skies, stills, logos). `art_uploads` counts our artwork uploads only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub art_uploads: u64,
    pub art_upload_bytes: u64,
    pub live_textures: usize,
    pub live_texture_bytes: u64,
    pub live_art_textures: usize,
    pub live_art_texture_bytes: u64,
}

/// Drop the alpha byte from an RGBA8 image when every pixel is opaque (RGB8, 3 bytes/px).
/// Returns `None` if any pixel is translucent.
pub fn opaque_rgb(rgba: &[u8]) -> Option<Vec<u8>> {
    let texels = rgba.as_chunks::<4>().0;
    if texels.len() * 4 != rgba.len() || texels.iter().any(|texel| texel[3] != 255) {
        return None;
    }
    let mut rgb = Vec::with_capacity(texels.len() * 3);
    for texel in texels {
        rgb.extend_from_slice(&texel[..3]);
    }
    Some(rgb)
}

/// Upload an opaque RGB8 image (3 bytes/px). `nuvio_gfx` sets LINEAR filtering and CLAMP_TO_EDGE.
pub fn upload_art_rgb(rgb: &[u8], w: u32, h: u32) -> u32 {
    note_upload(rgb.len() as u64);
    nuvio_gfx::gfx::upload_rgb(0, w as i32, h as i32, rgb.as_ptr())
}

/// Upload an RGBA8 image as RGB8 when fully opaque, otherwise RGBA8. Returns the GL texture.
/// `nuvio_gfx` sets LINEAR filtering and CLAMP_TO_EDGE on both paths.
pub fn upload_art(rgba: &[u8], w: u32, h: u32) -> u32 {
    let (tex, bytes) = match opaque_rgb(rgba) {
        Some(rgb) => {
            let bytes = rgb.len() as u64;
            (
                nuvio_gfx::gfx::upload_rgb(0, w as i32, h as i32, rgb.as_ptr()),
                bytes,
            )
        }
        None => (
            nuvio_gfx::gfx::upload_rgba(0, w as i32, h as i32, rgba.as_ptr()),
            rgba.len() as u64,
        ),
    };
    note_upload(bytes);
    tex
}

use std::sync::atomic::{AtomicU64, Ordering};

static ART_UPLOADS: AtomicU64 = AtomicU64::new(0);
static ART_UPLOAD_BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE_ART_TEXTURES: AtomicU64 = AtomicU64::new(0);
static LIVE_ART_BYTES: AtomicU64 = AtomicU64::new(0);

fn note_upload(bytes: u64) {
    ART_UPLOADS.fetch_add(1, Ordering::Relaxed);
    ART_UPLOAD_BYTES.fetch_add(bytes, Ordering::Relaxed);
}

fn note_art_live(bytes: u64) {
    LIVE_ART_TEXTURES.fetch_add(1, Ordering::Relaxed);
    LIVE_ART_BYTES.fetch_add(bytes, Ordering::Relaxed);
}

fn note_art_evicted(bytes: u64) {
    LIVE_ART_TEXTURES.fetch_sub(1, Ordering::Relaxed);
    LIVE_ART_BYTES.fetch_sub(bytes, Ordering::Relaxed);
}

/// Current renderer counters. `live_textures`/`live_texture_bytes` come from `nuvio_gfx`'s
/// texture ledger; call on the render thread.
pub fn stats() -> Stats {
    let (live_textures, live_texture_bytes) = nuvio_gfx::gfx::tex_ledger::totals();
    Stats {
        art_uploads: ART_UPLOADS.load(Ordering::Relaxed),
        art_upload_bytes: ART_UPLOAD_BYTES.load(Ordering::Relaxed),
        live_textures,
        live_texture_bytes,
        live_art_textures: LIVE_ART_TEXTURES.load(Ordering::Relaxed) as usize,
        live_art_texture_bytes: LIVE_ART_BYTES.load(Ordering::Relaxed),
    }
}

const fn plate_bytes() -> u64 {
    (PLATE_W as u64) * (PLATE_H as u64) * 3
}
const fn sky_bytes() -> u64 {
    (SKY_W as u64) * (SKY_H as u64) * 3
}
const fn still_bytes() -> u64 {
    (STILL_W as u64) * (STILL_H as u64) * 3
}
fn logo_bytes(rgba: &[u8], w: u32, h: u32) -> u64 {
    if opaque_rgb(rgba).is_some() {
        w as u64 * h as u64 * 3
    } else {
        w as u64 * h as u64 * 4
    }
}

/// One textured quad for [`draw_tex_quads`] (screen pixels, straight alpha tint, UV rect
/// `[u0, v0, u1, v1]`).
#[derive(Clone, Copy, Debug)]
pub struct TexQuad {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub uv: [f32; 4],
    pub tint: [f32; 4],
}

/// Draw many textured quads sampling ONE texture in a single call. Returns false when the batch
/// program is unavailable or a draw errored, so the caller can fall back to single draws.
pub fn draw_tex_quads(tex: u32, quads: &[TexQuad]) -> bool {
    use nuvio_gfx::gfx;
    if quads.is_empty() {
        return true;
    }
    std::thread_local! {
        static VERTS: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    VERTS.with(|cell| {
        let mut verts = cell.borrow_mut();
        verts.clear();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for q in quads {
            x0 = x0.min(q.x);
            y0 = y0.min(q.y);
            x1 = x1.max(q.x + q.w);
            y1 = y1.max(q.y + q.h);
            let [u0, v0, u1, v1] = q.uv;
            let corners = [
                (q.x, q.y, u0, v0),
                (q.x + q.w, q.y, u1, v0),
                (q.x, q.y + q.h, u0, v1),
                (q.x + q.w, q.y, u1, v0),
                (q.x, q.y + q.h, u0, v1),
                (q.x + q.w, q.y + q.h, u1, v1),
            ];
            for (px, py, u, v) in corners {
                verts.extend_from_slice(&[px, py, u, v]);
                verts.extend_from_slice(&q.tint);
            }
        }
        gfx::draw_tex_batch(tex, &verts, quads.len(), [x0, y0, x1 - x0, y1 - y0])
    })
}

/// One rounded-rect fill sprite for [`draw_rects`] (screen pixels, straight alpha colours).
#[derive(Clone, Copy, Debug)]
pub struct RectSprite {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub top: [f32; 4],
    pub bot: [f32; 4],
}

/// Draw many rounded-rect fills in one call (one triangle list, one program). Returns false when
/// the batch program is unavailable or a rounded clip is live, so the caller falls back to single
/// draws. Vertices are 16 floats: pos2, local2, shape4 (half w, half h, radius, 0), top4, bot4.
pub fn draw_rects(sprites: &[RectSprite]) -> bool {
    use nuvio_gfx::gfx;
    if sprites.is_empty() {
        return true;
    }
    gfx::warm_rect_batch();
    if !gfx::rect_batch_ready() || !gfx::rect_batch_allowed() {
        return false;
    }
    std::thread_local! {
        static VERTS: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    VERTS.with(|cell| {
        let mut verts = cell.borrow_mut();
        verts.clear();
        const AA: f32 = 1.0;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for s in sprites {
            let bleed = if s.radius >= 0.5 { AA } else { 0.0 };
            let left = s.x - bleed;
            let top = s.y - bleed;
            let w = s.w + 2.0 * bleed;
            let h = s.h + 2.0 * bleed;
            x0 = x0.min(left);
            y0 = y0.min(top);
            x1 = x1.max(left + w);
            y1 = y1.max(top + h);
            let cx = s.x + s.w * 0.5;
            let cy = s.y + s.h * 0.5;
            let half_w = s.w * 0.5;
            let half_h = s.h * 0.5;
            let corners = [
                (left, top),
                (left + w, top),
                (left, top + h),
                (left + w, top),
                (left, top + h),
                (left + w, top + h),
            ];
            for (px, py) in corners {
                verts.extend_from_slice(&[px, py, px - cx, py - cy, half_w, half_h, s.radius, 0.0]);
                verts.extend_from_slice(&s.top);
                verts.extend_from_slice(&s.bot);
            }
        }
        gfx::draw_rect_batch(&verts, sprites.len(), [x0, y0, x1 - x0, y1 - y0]);
        true
    })
}

/// GPU texture cache and residency policy for the app's artwork.
#[derive(Default)]
pub struct TextureCache {
    plates: HashMap<String, PlateTextures>,
    skies: HashMap<String, SkyTexture>,
    stills: HashMap<String, StillTexture>,
    logos: HashMap<String, LogoTexture>,
    use_clock: u64,
}

impl TextureCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_clock(&mut self) -> u64 {
        self.use_clock = self.use_clock.wrapping_add(1);
        self.use_clock
    }

    pub fn has_plate(&self, id: &str) -> bool {
        self.plates.contains_key(id)
    }

    pub fn has_sky(&self, id: &str) -> bool {
        self.skies.contains_key(id)
    }

    pub fn has_still(&self, id: &str) -> bool {
        self.stills.contains_key(id)
    }

    pub fn has_logo(&self, id: &str) -> bool {
        self.logos.contains_key(id)
    }

    /// `(plates, skies, stills, logos)` entry counts.
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        (
            self.plates.len(),
            self.skies.len(),
            self.stills.len(),
            self.logos.len(),
        )
    }

    /// Upload one poster texture unless it is already resident. The resting grade is applied in
    /// the shader (`gfx::draw_rest_image`), so no duplicate graded texture is stored.
    pub fn upload_plate(&mut self, id: &str, rgb: &[u8]) -> bool {
        if self.plates.contains_key(id) {
            return false;
        }
        let full_tex = upload_art_rgb(rgb, PLATE_W, PLATE_H);
        note_art_live(plate_bytes());
        let used = self.next_clock();
        self.plates.insert(
            id.to_owned(),
            PlateTextures {
                full: full_tex,
                used,
            },
        );
        true
    }

    pub fn upload_sky(&mut self, id: &str, rgb: &[u8]) -> bool {
        if self.skies.contains_key(id) {
            return false;
        }
        let tex = upload_art_rgb(rgb, SKY_W, SKY_H);
        note_art_live(sky_bytes());
        let used = self.next_clock();
        self.skies.insert(id.to_owned(), SkyTexture { tex, used });
        true
    }

    pub fn upload_still(&mut self, id: &str, rgb: &[u8]) -> bool {
        if self.stills.contains_key(id) {
            return false;
        }
        let tex = upload_art_rgb(rgb, STILL_W, STILL_H);
        note_art_live(still_bytes());
        let used = self.next_clock();
        self.stills
            .insert(id.to_owned(), StillTexture { tex, used });
        true
    }

    pub fn upload_logo(&mut self, id: &str, rgba: &[u8], w: u32, h: u32) -> bool {
        if self.logos.contains_key(id) {
            return false;
        }
        let tex = upload_art(rgba, w, h);
        let live_bytes = logo_bytes(rgba, w, h);
        note_art_live(live_bytes);
        let used = self.next_clock();
        self.logos.insert(
            id.to_owned(),
            LogoTexture {
                tex,
                w,
                h,
                used,
                live_bytes,
            },
        );
        true
    }

    /// Mark a poster texture as used and return its handle.
    pub fn touch_plate(&mut self, id: &str) -> Option<u32> {
        let clock = self.next_clock();
        let tex = self.plates.get_mut(id)?;
        tex.used = clock;
        Some(tex.full)
    }

    /// Mark a backdrop texture as used and return its handle.
    pub fn touch_sky(&mut self, id: &str) -> Option<u32> {
        let clock = self.next_clock();
        let tex = self.skies.get_mut(id)?;
        tex.used = clock;
        Some(tex.tex)
    }

    pub fn touch_still(&mut self, id: &str) -> Option<u32> {
        let clock = self.next_clock();
        let tex = self.stills.get_mut(id)?;
        tex.used = clock;
        Some(tex.tex)
    }

    pub fn touch_logo(&mut self, id: &str) -> Option<(u32, u32, u32)> {
        let clock = self.next_clock();
        let tex = self.logos.get_mut(id)?;
        tex.used = clock;
        Some((tex.tex, tex.w, tex.h))
    }

    /// Keep the caches bounded by evicting least-recently-used entries and deleting their GL
    /// textures. Backdrops pinned by `sky_shown`/`sky_target` are never evicted.
    pub fn trim(&mut self, sky_shown: Option<&str>, sky_target: Option<&str>) -> Evictions {
        let mut out = Evictions::default();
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
                nuvio_gfx::gfx::delete_tex(tex.full);
                note_art_evicted(plate_bytes());
                out.plates.push(id);
            }
        }
        while self.skies.len() > MAX_SKIES {
            let Some(id) = self
                .skies
                .iter()
                .filter(|(id, _)| Some(id.as_str()) != sky_shown && Some(id.as_str()) != sky_target)
                .min_by_key(|(_, tex)| tex.used)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            if let Some(tex) = self.skies.remove(&id) {
                nuvio_gfx::gfx::delete_tex(tex.tex);
                note_art_evicted(sky_bytes());
                out.skies.push(id);
            }
        }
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
                nuvio_gfx::gfx::delete_tex(tex.tex);
                note_art_evicted(still_bytes());
                out.stills.push(id);
            }
        }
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
                nuvio_gfx::gfx::delete_tex(tex.tex);
                note_art_evicted(tex.live_bytes);
                out.logos.push(id);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_rgb_strips_alpha_only_when_every_pixel_is_opaque() {
        assert_eq!(
            opaque_rgb(&[1, 2, 3, 255, 4, 5, 6, 255]),
            Some(vec![1, 2, 3, 4, 5, 6])
        );
        assert_eq!(opaque_rgb(&[1, 2, 3, 255, 4, 5, 6, 254]), None);
        assert_eq!(opaque_rgb(&[1, 2, 3]), None);
    }

    #[test]
    fn empty_cache_has_nothing_to_trim() {
        let mut cache = TextureCache::new();
        assert_eq!(cache.counts(), (0, 0, 0, 0));
        assert!(!cache.has_plate("x"));
        assert_eq!(cache.trim(None, None), Evictions::default());
    }
}
