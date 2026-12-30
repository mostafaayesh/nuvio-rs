//! Pure-Rust TTF text backend for `text.rs`.
//!
//! `text.rs` used to call SDL2_ttf (`TTF_*` / `SDL_FreeSurface`), which tied every build — and the
//! television binary in particular — to SDL's FreeType wrapper and its shared library. This module
//! keeps the same small surface the renderer needs (open a face at a pixel size, measure, render
//! white-on-clear anti-aliased RGBA, read ascent/height) over `fontdue`, a pure-Rust rasterizer.
//!
//! Font files are parsed once and shared across all sizes: `fontdue::Font` owns all parsed glyphs,
//! so parsing a face such as the 13 MB CJK font once per size would cost both CPU and RAM. The
//! per-size handle only stores the shared font, pixel size and metrics.

#![allow(non_snake_case)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, CStr};
use std::sync::{Arc, Mutex, OnceLock};

use fontdue::{Font, FontSettings};

/// A face opened at one pixel size. `font` is shared between sizes.
pub(crate) struct TtfFont {
    font: Arc<Font>,
    px: f32,
    bold: bool,
    ascent: c_int,
    height: c_int,
}

/// White-on-clear rendered text: RGBA bytes, row-major, `pitch = w * 4`.
pub(crate) struct SdlSurface {
    pub(crate) w: c_int,
    pub(crate) h: c_int,
    pub(crate) pitch: c_int,
    pub(crate) pixels: Vec<u8>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SdlColor {
    pub(crate) r: u8,
    pub(crate) g: u8,
    pub(crate) b: u8,
    pub(crate) a: u8,
}

const TTF_STYLE_BOLD: c_int = 0x01;

/// Parsed font cache: keyed by path, shared by every size handle of that face.
static FONTS: OnceLock<Mutex<HashMap<String, Option<Arc<Font>>>>> = OnceLock::new();

fn load_font(path: &str) -> Option<Arc<Font>> {
    let cache = FONTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(entry) = map.get(path) {
        return entry.clone();
    }
    let parsed = std::fs::read(path)
        .ok()
        .and_then(|bytes| {
            Font::from_bytes(
                bytes,
                FontSettings {
                    scale: 40.0,
                    // UI text is rasterized per character; GSUB ligature/substitution glyphs would
                    // only add parse work and memory for glyphs that are never drawn.
                    load_substitutions: false,
                    ..FontSettings::default()
                },
            )
            .ok()
        })
        .map(Arc::new);
    map.insert(path.to_owned(), parsed.clone());
    parsed
}

/// Initialise the text backend. Kept as a function because the old SDL_ttf API had one; the pure
/// backend has no global state to initialise.
pub(crate) fn TTF_Init() -> c_int {
    0
}

pub(crate) fn TTF_OpenFont(file: *const c_char, ptsize: c_int) -> *mut TtfFont {
    if file.is_null() || ptsize <= 0 {
        return std::ptr::null_mut();
    }
    let path = unsafe { CStr::from_ptr(file) }.to_string_lossy();
    let Some(font) = load_font(&path) else {
        return std::ptr::null_mut();
    };
    let px = ptsize as f32;
    let (ascent, height) = match font.horizontal_line_metrics(px) {
        Some(metrics) => (
            metrics.ascent.round() as c_int,
            metrics.new_line_size.round() as c_int,
        ),
        None => ((px * 0.8).round() as c_int, px.round() as c_int),
    };
    let height = height.max(ascent + 1).max(1);
    Box::into_raw(Box::new(TtfFont {
        font,
        px,
        bold: false,
        ascent,
        height,
    }))
}

pub(crate) fn TTF_SetFontStyle(font: *mut TtfFont, style: c_int) {
    if !font.is_null() {
        unsafe { (*font).bold = style & TTF_STYLE_BOLD != 0 };
    }
}

/// Pure-Rust rasterization has no FreeType hinting modes; keep the call site and the API intact.
pub(crate) fn TTF_SetFontHinting(_font: *mut TtfFont, _hinting: c_int) {}

pub(crate) fn TTF_FontAscent(font: *mut TtfFont) -> c_int {
    if font.is_null() {
        0
    } else {
        unsafe { (*font).ascent }
    }
}

pub(crate) fn TTF_FontHeight(font: *mut TtfFont) -> c_int {
    if font.is_null() {
        0
    } else {
        unsafe { (*font).height }
    }
}

fn line_advance(font: &Font, line: &str, px: f32) -> f32 {
    let mut pen = 0.0f32;
    let mut previous: Option<char> = None;
    for ch in line.chars() {
        if let Some(left) = previous {
            if let Some(kern) = font.horizontal_kern(left, ch, px) {
                pen += kern;
            }
        }
        let metrics = font.metrics(ch, px);
        pen += metrics.advance_width;
        previous = Some(ch);
    }
    pen.max(0.0)
}

fn measured(text: &str, font: &TtfFont) -> (c_int, c_int) {
    if text.is_empty() {
        return (0, font.height);
    }
    let mut lines = text.split('\n');
    let mut width = lines
        .by_ref()
        .map(|line| line_advance(&font.font, line, font.px))
        .fold(0.0f32, f32::max);
    let count = text.split('\n').count().max(1);
    if width <= 0.0 {
        width = 0.0;
    }
    let w = if width <= 0.0 {
        0
    } else {
        width.ceil() as c_int
    };
    let _ = &mut lines;
    (w, font.height.saturating_mul(count as c_int))
}

pub(crate) fn TTF_SizeUTF8(
    font: *mut TtfFont,
    text: *const c_char,
    w: *mut c_int,
    h: *mut c_int,
) -> c_int {
    if font.is_null() || text.is_null() || w.is_null() || h.is_null() {
        return -1;
    }
    let bytes = unsafe { CStr::from_ptr(text) }.to_bytes();
    let Ok(text) = std::str::from_utf8(bytes) else {
        return -1;
    };
    let (width, height) = measured(text, unsafe { &*font });
    unsafe {
        *w = width;
        *h = height;
    }
    0
}

fn surface(width: usize, height: usize) -> Option<SdlSurface> {
    let w = c_int::try_from(width).ok()?;
    let h = c_int::try_from(height).ok()?;
    let pitch = w.checked_mul(4)?;
    let len = usize::try_from(pitch).ok()?.checked_mul(height)?;
    Some(SdlSurface {
        w,
        h,
        pitch,
        pixels: vec![0u8; len],
    })
}

fn blit_glyph(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    glyph_w: usize,
    glyph_h: usize,
    bitmap: &[u8],
    color: &SdlColor,
    bold: bool,
) {
    for row in 0..glyph_h {
        let y = top + row as i32;
        if y < 0 || y >= height as i32 {
            continue;
        }
        for col in 0..glyph_w {
            let Some(&coverage) = bitmap.get(row * glyph_w + col) else {
                continue;
            };
            if coverage == 0 {
                continue;
            }
            let x = left + col as i32;
            if x < 0 || x >= width as i32 {
                continue;
            }
            let alpha = ((u16::from(coverage) * u16::from(color.a) + 127) / 255) as u8;
            let index = (y as usize * width + x as usize) * 4;
            // SDL_ttf Blended is white-on-clear; overlapping glyphs (combining marks) take the
            // stronger coverage instead of overwriting it.
            if alpha >= pixels[index + 3] {
                pixels[index] = color.r;
                pixels[index + 1] = color.g;
                pixels[index + 2] = color.b;
                pixels[index + 3] = alpha;
            }
            if bold && x + 1 < width as i32 {
                let index = index + 4;
                if alpha > pixels[index + 3] {
                    pixels[index] = color.r;
                    pixels[index + 1] = color.g;
                    pixels[index + 2] = color.b;
                    pixels[index + 3] = alpha;
                }
            }
        }
    }
}

pub(crate) fn TTF_RenderUTF8_Blended(
    font: *mut TtfFont,
    text: *const c_char,
    fg: SdlColor,
) -> *mut SdlSurface {
    if font.is_null() || text.is_null() {
        return std::ptr::null_mut();
    }
    let bytes = unsafe { CStr::from_ptr(text) }.to_bytes();
    let Ok(text) = std::str::from_utf8(bytes) else {
        return std::ptr::null_mut();
    };
    let ttf = unsafe { &*font };
    let (width, height) = measured(text, ttf);
    let Some(mut out) = surface(width.max(1) as usize, height.max(1) as usize) else {
        return std::ptr::null_mut();
    };
    let width = out.w as usize;
    let height = out.h as usize;
    let mut line_top = 0i32;
    for line in text.split('\n') {
        let mut pen = 0.0f32;
        let mut previous: Option<char> = None;
        for ch in line.chars() {
            if let Some(left) = previous {
                if let Some(kern) = ttf.font.horizontal_kern(left, ch, ttf.px) {
                    pen += kern;
                }
            }
            let (metrics, bitmap) = ttf.font.rasterize(ch, ttf.px);
            let baseline = line_top + ttf.ascent;
            let left = pen.round() as i32 + metrics.xmin;
            let top = baseline - (metrics.ymin + metrics.height as i32);
            blit_glyph(
                &mut out.pixels,
                width,
                height,
                left,
                top,
                metrics.width,
                metrics.height,
                &bitmap,
                &fg,
                ttf.bold,
            );
            pen += metrics.advance_width;
            previous = Some(ch);
        }
        line_top += ttf.height;
    }
    Box::into_raw(Box::new(out))
}

pub(crate) fn SDL_FreeSurface(surface: *mut SdlSurface) {
    if !surface.is_null() {
        unsafe { drop(Box::from_raw(surface)) };
    }
}
