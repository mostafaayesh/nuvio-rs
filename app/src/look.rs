//! The Cabin design system: palette, rounded surfaces, shadows, and the generated pixel-art
//! background/hero textures. All colours come from the six-tone Cabin palette plus Fire.

use nuvio_ui::{Painter, Rect};
use std::cell::RefCell;
use std::os::raw::{c_int, c_uint};
use std::sync::OnceLock;

pub const fn rgb(hex: u32) -> [f32; 4] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    ]
}

pub const T0: [f32; 4] = rgb(0x0F1A24);
pub const T1: [f32; 4] = rgb(0x1E2C38);
pub const T2: [f32; 4] = rgb(0x3A4D58);
pub const T4: [f32; 4] = rgb(0xE0B693);
pub const T5: [f32; 4] = rgb(0xFFE8C2);
pub const FIRE: [f32; 4] = rgb(0xFF9E3D);

const TONES: [[u8; 3]; 6] = [
    [0x0F, 0x1A, 0x24],
    [0x1E, 0x2C, 0x38],
    [0x3A, 0x4D, 0x58],
    [0x7A, 0x66, 0x60],
    [0xE0, 0xB6, 0x93],
    [0xFF, 0xE8, 0xC2],
];

pub fn with_a(col: [f32; 4], alpha: f32) -> [f32; 4] {
    [col[0], col[1], col[2], col[3] * alpha]
}

const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_NEAREST: i32 = 0x2600;

extern "C" {
    fn glBindTexture(target: u32, texture: u32);
    fn glTexParameteri(target: u32, pname: u32, param: i32);
}

struct Textures {
    background: u32,
    hero: u32,
}

static TEXTURES: OnceLock<Textures> = OnceLock::new();

fn upload_nearest(rgba: &[u8], w: usize, h: usize) -> u32 {
    let tex = nuvio_gfx::gfx::upload_rgba(0, w as c_int, h as c_int, rgba.as_ptr());
    unsafe {
        glBindTexture(GL_TEXTURE_2D, tex as c_uint);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    }
    tex
}

/// Uploads the generated background and hero textures. Call once after the GL context exists.
pub fn init() {
    TEXTURES.get_or_init(|| Textures {
        background: upload_nearest(&background_pixels(), 960, 540),
        hero: upload_nearest(&hero_pixels(), 740, 280),
    });
}

fn textures() -> &'static Textures {
    TEXTURES.get().expect("look::init must run before drawing")
}

pub fn draw_background(p: Painter) {
    p.tex(
        textures().background,
        Rect::new(0.0, 0.0, 1920.0, 1080.0),
        0.0,
        [1.0, 1.0, 1.0, 1.0],
    );
}

pub fn draw_hero(p: Painter) {
    p.tex(
        textures().hero,
        Rect::new(340.0, 96.0, 1480.0, 560.0),
        32.0,
        [1.0, 1.0, 1.0, 1.0],
    );
}

// ---------------------------------------------------------------------------------------------
// blue noise + texture generation
// ---------------------------------------------------------------------------------------------

fn blue_noise(side: usize, seed: u64) -> Vec<f32> {
    let count = side * side;
    let mut out = vec![0.0f32; count];
    let mut near = vec![0.0f64; count];
    let mut state = seed;
    for n in &mut near {
        state = (state * 16807) % 2147483647;
        *n = (state as f64 / 2147483647.0) * 1e-3;
    }
    for rank in 0..count {
        let mut place = 0;
        for i in 1..count {
            if near[i] < near[place] {
                place = i;
            }
        }
        out[place] = rank as f32 / count as f32;
        near[place] = f64::INFINITY;
        let px = (place % side) as isize;
        let py = (place / side) as isize;
        for dy in -7..=7isize {
            for dx in -7..=7isize {
                let x = (px + dx + side as isize) % side as isize;
                let y = (py + dy + side as isize) % side as isize;
                near[(y * side as isize + x) as usize] +=
                    (-((dx * dx + dy * dy) as f64) / 4.2).exp();
            }
        }
    }
    out
}

fn noise_at(noise: &[f32], x: usize, y: usize) -> f32 {
    noise[(y % 32) * 32 + (x % 32)]
}

fn background_pixels() -> Vec<u8> {
    let noise = blue_noise(32, 7);
    let (w, h) = (960usize, 540usize);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let v = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let u = x as f32 / (w - 1) as f32;
            let mut tone = 0.055 + 0.085 * (1.0 - v);
            tone += 0.095 * (-(((u - 0.64) / 0.55).powi(2) + ((v - 0.42) / 0.62).powi(2))).exp();
            let tone = tone.clamp(0.02, 0.195);
            let idx = ((tone * 5.0 + noise_at(&noise, x, y)).floor() as i32).clamp(0, 1) as usize;
            let c = TONES[idx];
            let o = (y * w + x) * 4;
            out[o] = c[0];
            out[o + 1] = c[1];
            out[o + 2] = c[2];
            out[o + 3] = 255;
        }
    }
    out
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next(&mut self) -> f64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    fn int(&mut self, lo: i32, hi: i32) -> i32 {
        lo + ((hi - lo + 1) as f64 * self.next()) as i32
    }
}

fn ridge(w: usize, h: usize, base: f64, amp: f64, rough: f64, rng: &mut Rng) -> Vec<f64> {
    let mut y = vec![base * h as f64; w];
    let freqs = [0.75f64, 1.7, 3.4, 5.6];
    let weights = [0.55f64, 0.30, 0.16, 0.07];
    let phases: Vec<f64> = (0..4)
        .map(|_| rng.range(0.0, std::f64::consts::TAU))
        .collect();
    for (x, slot) in y.iter_mut().enumerate() {
        let u = x as f64 / w as f64;
        let mut v = 0.0;
        for i in 0..4 {
            v += amp
                * h as f64
                * weights[i]
                * (std::f64::consts::TAU * freqs[i] * u + phases[i]).sin();
        }
        *slot = base * h as f64 + v;
    }
    if rough > 0.0 {
        let jitter: Vec<f64> = (0..w).map(|_| rng.range(-rough, rough)).collect();
        for x in 0..w {
            let l = jitter[x.saturating_sub(1)];
            let c = jitter[x];
            let r = jitter[(x + 1).min(w - 1)];
            y[x] += 0.25 * l + 0.5 * c + 0.25 * r;
        }
    }
    y
}

fn set_px(art: &mut [[u8; 3]], w: usize, h: usize, x: i32, y: i32, c: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
        art[y as usize * w + x as usize] = c;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pine(
    art: &mut [[u8; 3]],
    w: usize,
    h: usize,
    base_y: i32,
    cx: i32,
    height: i32,
    width: i32,
    color: [u8; 3],
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    let top = base_y - height;
    for y in (base_y - (height as f64 * 0.32) as i32).max(0)..=base_y.min(h as i32 - 1) {
        for x in cx - 1..=cx + 1 {
            set_px(art, w, h, x, y, color);
        }
    }
    let tiers = 6;
    let foliage_h = height as f64 * 0.82;
    for t in 0..tiers {
        let t_top = top as f64 + foliage_h * t as f64 / tiers as f64;
        let t_bot = top as f64 + foliage_h * (t as f64 + 1.38) / tiers as f64;
        let prog = (t + 1) as f64 / tiers as f64;
        let half = ((width as f64 * 0.5 * (0.16 + 0.84 * prog)) as i32).max(2);
        let y_end = t_bot
            .min(base_y as f64 - height as f64 * 0.05)
            .min(h as f64 - 1.0);
        for y in t_top as i32..=y_end as i32 {
            let p = ((y as f64 - t_top) / (t_bot - t_top).max(1.0)).clamp(0.0, 1.0);
            let hw = ((half as f64 * (0.14 + 0.86 * p)) as i32).max(1);
            for x in cx - hw..=cx + hw {
                if (x - cx).abs() == hw && rng.next() < 0.28 {
                    continue;
                }
                set_px(art, w, h, x, y, color);
            }
        }
    }
}

fn hero_pixels() -> Vec<u8> {
    let noise = blue_noise(32, 7);
    let (iw, ih) = (734usize, 274usize);
    let mut rng = Rng::new(2031);
    let mut tone = vec![0.0f32; iw * ih];

    let sx = 0.635 * iw as f64;
    let sy = 0.468 * ih as f64;
    let sr = 0.098 * ih as f64;
    let clouds: Vec<(f64, f64, f64, f64, f64, f64)> = (0..5)
        .map(|_| {
            (
                rng.range(0.32, 0.53),
                rng.range(0.010, 0.024),
                rng.range(0.0, std::f64::consts::TAU),
                rng.range(0.025, 0.055),
                rng.range(4.0, 9.0),
                rng.range(0.0, std::f64::consts::TAU),
            )
        })
        .collect();
    for y in 0..ih {
        let v = y as f64 / (ih - 1) as f64;
        for x in 0..iw {
            let u = x as f64 / (iw - 1) as f64;
            let sky = (v / 0.62).clamp(0.0, 1.0);
            let mut t = 0.07 + 0.40 * sky.powf(2.35);
            let dx = x as f64 - sx;
            let dy = y as f64 - sy;
            let dist = (dx * dx + dy * dy).sqrt();
            t += 0.42 * (-(dist / (sr * 2.8)).powi(2)).exp();
            for &(yc, thick, phase, amp, gate_f, gate_p) in &clouds {
                let wave = 0.010 * (u * 7.0 + phase).sin();
                let streak = (-(((v - yc - wave) / thick).powi(2))).exp();
                let gate = 0.5 + 0.5 * (u * gate_f + gate_p).sin();
                t += amp * streak * gate * gate;
            }
            tone[y * iw + x] = t.clamp(0.0, 1.0) as f32;
        }
    }

    let far = ridge(iw, ih, 0.585, 0.10, 0.9, &mut rng);
    let mid = ridge(iw, ih, 0.685, 0.075, 1.1, &mut rng);
    let near = ridge(iw, ih, 0.805, 0.038, 0.7, &mut rng);
    for y in 0..ih {
        for x in 0..iw {
            let t = &mut tone[y * iw + x];
            let depth = y as f64 - far[x];
            if depth >= 0.0 {
                *t = (0.36 + 0.10 * (-depth / (ih as f64 * 0.11)).exp()) as f32;
            }
            let dx = x as f64 - sx;
            let dy = y as f64 - sy;
            let in_sun = dx * dx + dy * dy <= sr * sr && (y as f64) < far[x];
            if in_sun {
                *t = 1.0;
            }
            if y as f64 >= mid[x] {
                *t = 0.20;
            }
            if y as f64 >= near[x] {
                *t = 0.0;
            }
        }
    }

    let mut art = vec![[0u8; 3]; iw * ih];
    for y in 0..ih {
        for x in 0..iw {
            let grain = noise_at(&noise, x, y);
            let idx = ((tone[y * iw + x] * 5.0 + grain).floor() as i32).clamp(0, 5) as usize;
            art[y * iw + x] = TONES[idx];
        }
    }

    let t3 = TONES[3];
    let t4 = TONES[4];
    let t0 = TONES[0];
    let rim =
        |art: &mut [[u8; 3]], curve: &[f64], col: [u8; 3], skip: Option<fn(usize) -> bool>| {
            for x in 0..iw {
                if skip.is_some_and(|f| f(x)) {
                    continue;
                }
                let y = curve[x].round() as i32;
                if y >= 1 && y < ih as i32 - 1 {
                    art[y as usize * iw + x] = col;
                }
            }
        };
    for x in 0..iw {
        let y = far[x].round() as i32;
        if y >= 1 && y < ih as i32 - 1 {
            let xf = x as f64 / iw as f64;
            art[y as usize * iw + x] = if (0.40..=0.88).contains(&xf) { t4 } else { t3 };
        }
    }
    rim(&mut art, &mid, t4, None);
    rim(&mut art, &near, t3, Some(|x| matches!((x * 7) % 23, 0..=2)));

    // Fire lookout silhouette on the middle ridge.
    let tx = (0.705 * iw as f64) as i32;
    let tbase = mid[tx as usize].round() as i32;
    let top = tbase - 25;
    for y in top + 8..=tbase {
        let frac = (y - (top + 8)) as f64 / (tbase - top - 8).max(1) as f64;
        let lx = tx - 5 + (3.0 * (1.0 - frac)) as i32;
        let rx = tx + 5 - (3.0 * (1.0 - frac)) as i32;
        set_px(&mut art, iw, ih, lx, y, t0);
        set_px(&mut art, iw, ih, rx, y, t0);
    }
    for i in 0..6 {
        set_px(&mut art, iw, ih, tx - 2 + i, top + 10 + i, t0);
        set_px(&mut art, iw, ih, tx + 2 - i, top + 10 + i, t0);
    }
    for y in top..top + 8 {
        for x in tx - 7..=tx + 7 {
            set_px(&mut art, iw, ih, x, y, t0);
        }
    }
    for i in 0..4 {
        for x in tx - 8 + i..=tx + 8 - i {
            set_px(&mut art, iw, ih, x, top - 4 + i, t0);
        }
    }
    for i in 0..5 {
        set_px(&mut art, iw, ih, tx, top - 9 + i, t0);
    }

    // Foreground pines framing the poster.
    let pines = [
        (0.045, 0.56, 0.98, 3u64),
        (0.095, 0.36, 0.94, 5),
        (0.155, 0.62, 0.99, 2),
        (0.835, 0.58, 0.97, 7),
        (0.895, 0.44, 0.95, 11),
        (0.955, 0.66, 0.98, 13),
    ];
    for &(cx_f, h_f, b_f, ts) in &pines {
        let cx = (cx_f * iw as f64) as i32;
        let height = (h_f * ih as f64 * 0.92) as i32;
        let width = (height as f64 * 0.52) as i32;
        draw_pine(
            &mut art,
            iw,
            ih,
            (b_f * ih as f64) as i32,
            cx,
            height,
            width,
            t0,
            2031u64.wrapping_mul(17).wrapping_add(ts),
        );
    }
    for _ in 0..14 {
        let px = rng.int(5, iw as i32 - 6);
        if (px - tx).abs() < 14 {
            continue;
        }
        let ph = rng.int(6, 15);
        let py = mid[px as usize].round() as i32;
        for i in 0..ph {
            let half = ((i as f64 / ph as f64) * 3.0) as i32;
            for x in px - half..=px + half {
                set_px(&mut art, iw, ih, x, py - ph + i, t0);
            }
        }
    }

    // Frame: 3 art pixels of dither around the picture; whole 740x280 RGBA texture.
    let (ow, oh, frame) = (740usize, 280usize, 3usize);
    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        for x in 0..ow {
            let idx = ((0.30f64 * 5.0 + noise_at(&noise, x, y) as f64).floor() as i32).clamp(0, 5)
                as usize;
            let mut c = TONES[idx];
            if x >= frame && x < frame + iw && y >= frame && y < frame + ih {
                c = art[(y - frame) * iw + (x - frame)];
            }
            let o = (y * ow + x) * 4;
            out[o] = c[0];
            out[o + 1] = c[1];
            out[o + 2] = c[2];
            out[o + 3] = 255;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// drawing helpers
// ---------------------------------------------------------------------------------------------

thread_local! {
    static TEXT_BUF: RefCell<[u8; 1024]> = const { RefCell::new([0u8; 1024]) };
}

fn with_cstr<R>(value: &str, f: impl FnOnce(*const u8) -> R) -> R {
    let mut end = value.len().min(1023);
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    let source = &value[..end];
    TEXT_BUF.with(|cell| {
        let mut buf = cell.borrow_mut();
        for (dst, byte) in buf.iter_mut().zip(source.bytes()) {
            *dst = if byte == 0 { b' ' } else { byte };
        }
        buf[source.len()] = 0;
        f(buf.as_ptr())
    })
}

#[allow(clippy::too_many_arguments)]
pub fn text(
    p: Painter,
    value: &str,
    x: f32,
    y: f32,
    size: i32,
    color: [f32; 4],
    align: i32,
    bold: i32,
) {
    with_cstr(value, |ptr| {
        p.text(ptr.cast(), x, y, size, color, align, bold);
    });
}

/// Text centered vertically on `cy` by its cap band.
#[allow(clippy::too_many_arguments)]
pub fn text_vcenter(
    p: Painter,
    value: &str,
    x: f32,
    cy: f32,
    size: i32,
    color: [f32; 4],
    align: i32,
    bold: i32,
) {
    let y = nuvio_gfx::text::text_vcenter_y(size, bold, cy);
    text(p, value, x, y, size, color, align, bold);
}

pub fn text_width(value: &str, size: i32, bold: i32) -> f32 {
    with_cstr(value, |ptr| {
        nuvio_gfx::text::text_width(ptr.cast(), size, bold)
    })
}

/// Uppercase tracking used by the mockup's labels; draws each character with its measured width.
#[allow(clippy::too_many_arguments)]
pub fn tracked(
    p: Painter,
    value: &str,
    x: f32,
    y: f32,
    size: i32,
    color: [f32; 4],
    align: i32,
    bold: i32,
    spacing: f32,
) -> f32 {
    let chars: Vec<char> = value.chars().collect();
    let mut total = 0.0;
    for (i, ch) in chars.iter().enumerate() {
        let mut buf = [0u8; 4];
        total += text_width(ch.encode_utf8(&mut buf), size, bold);
        if i + 1 < chars.len() {
            total += spacing;
        }
    }
    let mut cx = match align {
        1 => x - total * 0.5,
        2 => x - total,
        _ => x,
    };
    for ch in chars.iter() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        text(p, s, cx, y, size, color, 0, bold);
        cx += text_width(s, size, bold) + spacing;
    }
    total
}

/// Vertical position of a line of tracked text centered on `cy`.
#[allow(clippy::too_many_arguments)]
pub fn tracked_vcenter(
    p: Painter,
    value: &str,
    x: f32,
    cy: f32,
    size: i32,
    color: [f32; 4],
    align: i32,
    bold: i32,
    spacing: f32,
) -> f32 {
    let y = nuvio_gfx::text::text_vcenter_y(size, bold, cy);
    tracked(p, value, x, y, size, color, align, bold, spacing)
}

/// A flat rounded rectangle at `r` with colour `col` (alpha supported).
pub fn surface(p: Painter, r: Rect, radius: f32, col: [f32; 4]) {
    p.rect(r, radius, col, col, 0.0);
}

/// A rounded card with a ghost-blue drop shadow and top-weighted rim light.
pub fn card(p: Painter, r: Rect, radius: f32, focused: bool, gloss: bool) {
    if focused {
        shadow(p, r, radius, 8.0, 0.62, 3.0, 2);
        surface(p, r, radius, FIRE);
        if gloss {
            gloss_fire(p, r, radius);
        }
        rim(p, r, radius, 2.0, 0.22, 1.0);
    } else {
        shadow(p, r, radius, 5.0, 0.42, 2.0, 2);
        let top = with_a(T1, 0.36);
        let bot = with_a(T1, 0.29);
        p.rect_rimmed_w(r, radius, top, bot, with_a(T5, 0.10), 1.0, 2.0);
    }
}

/// Stepped flat drop shadow (no blur), matching the pixel-art surfaces.
pub fn shadow(p: Painter, r: Rect, radius: f32, dy: f32, alpha: f32, spread: f32, layers: u8) {
    for i in 0..layers {
        let grow = spread * (layers - i) as f32;
        let off = dy + i as f32 * 2.0;
        let sr = Rect::new(r.x - grow, r.y + off, r.w + grow * 2.0, r.h + grow * 2.0);
        surface(
            p,
            sr,
            radius + grow,
            with_a(T0, alpha * (i + 1) as f32 / (layers + 1) as f32),
        );
    }
}

/// Top inner rim highlight with a fade down the sides.
pub fn rim(p: Painter, r: Rect, radius: f32, width: f32, alpha: f32, top_weight: f32) {
    p.rect_rimmed_w(
        r,
        radius,
        [0.0; 4],
        [0.0; 4],
        with_a(T5, alpha),
        top_weight,
        width,
    );
}

/// Soft top gloss used only on focused Fire elements.
pub fn gloss_fire(p: Painter, r: Rect, radius: f32) {
    let h = r.h * 0.46;
    let gr = Rect::new(r.x + 3.0, r.y + 2.0, r.w - 6.0, h);
    let top = with_a(T5, 0.20);
    let bot = with_a(T5, 0.0);
    p.rect(gr, (radius - 2.0).max(2.0), top, bot, 0.0);
}

/// A flat outline rounded box (used for the focused Fire capsule's inner rim and key hints).
pub fn outline(p: Painter, r: Rect, radius: f32, width: f32, col: [f32; 4]) {
    p.rring(r, radius, width, col);
}

/// Pixel icon drawn in 2x2 art-pixel blocks.
pub fn icon(p: Painter, x: f32, y: f32, pattern: &[&str], col: [f32; 4], px: f32) {
    for (row, line) in pattern.iter().enumerate() {
        for (col_i, ch) in line.chars().enumerate() {
            if ch == '#' {
                let r = Rect::new(x + col_i as f32 * px, y + row as f32 * px, px, px);
                surface(p, r, 0.0, col);
            }
        }
    }
}

pub const EMBLEM: [&str; 8] = [
    "......##........",
    ".....####.......",
    "....######......",
    "...###..###.....",
    "..###....###....",
    ".###......###.##",
    "###........#####",
    "################",
];

pub const ICON_HOME: [&str; 9] = [
    "....##....",
    "...####...",
    "..######..",
    ".########.",
    "##########",
    "##.####.##",
    "##.####.##",
    "##.####.##",
    "##########",
];
pub const ICON_MOVIES: [&str; 7] = [
    "##########",
    "##.##.##.#",
    "##########",
    "##.##.##.#",
    "##########",
    "##.##.##.#",
    "##########",
];
pub const ICON_SERIES: [&str; 8] = [
    "##########",
    "##########",
    "#........#",
    "#........#",
    "#........#",
    "##########",
    "....##....",
    "..######..",
];
pub const ICON_LIBRARY: [&str; 8] = [
    "..######..",
    ".########.",
    "#........#",
    "#.######.#",
    "#.######.#",
    "#.######.#",
    "#........#",
    "##########",
];
pub const ICON_SEARCH: [&str; 8] = [
    "..#####...",
    ".#######..",
    "###...###.",
    "##.....##.",
    "##.....##.",
    ".###...##.",
    "..#####.#.",
    ".......###",
];
pub const ICON_PLAY: [&str; 10] = [
    "##........",
    "####......",
    "######....",
    "########..",
    "##########",
    "##########",
    "########..",
    "######....",
    "####......",
    "##........",
];

pub const NAV_LABELS: [&str; 5] = ["Home", "Movies", "Series", "Library", "Search"];
pub const NAV_ICONS: [&[&str]; 5] = [
    &ICON_HOME,
    &ICON_MOVIES,
    &ICON_SERIES,
    &ICON_LIBRARY,
    &ICON_SEARCH,
];

/// Fixed text for a screen: Nuvio wordmark, sidebar, and the top status line.
pub fn sidebar(
    p: Painter,
    active: Option<usize>,
    focused: Option<usize>,
    items_right: &str,
    account_title: &str,
    account_detail: &str,
) {
    // Floating translucent sidebar panel.
    let panel = Rect::new(24.0, 24.0, 252.0, 1000.0);
    shadow(p, panel, 28.0, 10.0, 0.60, 4.0, 2);
    p.rect_rimmed_w(
        panel,
        28.0,
        with_a(T1, 0.46),
        with_a(T1, 0.42),
        with_a(T5, 0.12),
        1.0,
        2.0,
    );
    surface(p, Rect::new(56.0, 146.0, 187.0, 2.0), 1.0, with_a(T2, 0.60));

    icon(p, 56.0, 62.0, &EMBLEM, T4, 2.0);
    tracked(p, "NUVIO", 100.0, 52.0, 44, T5, 0, 1, 5.0);
    tracked(p, "NATIVE TELEVISION", 56.0, 112.0, 13, T4, 0, 1, 2.0);

    for i in 0..5 {
        let yy = 182.0 + i as f32 * 70.0;
        let is_focus = focused == Some(i);
        let is_active = active == Some(i);
        if is_focus {
            let pill = Rect::new(48.0, yy - 2.0, 204.0, 66.0);
            surface(p, pill, 16.0, FIRE);
            gloss_fire(p, pill, 16.0);
            icon(p, 62.0, yy + 15.0, NAV_ICONS[i], T0, 2.0);
            text_vcenter(p, NAV_LABELS[i], 104.0, yy + 31.0, 31, T0, 0, 1);
        } else {
            if is_active {
                let pill = Rect::new(48.0, yy - 2.0, 204.0, 66.0);
                surface(p, pill, 16.0, with_a(T4, 0.12));
                outline(p, pill, 16.0, 2.0, with_a(T4, 0.28));
                surface(p, Rect::new(38.0, yy + 12.0, 4.0, 42.0), 2.0, T4);
                icon(p, 62.0, yy + 15.0, NAV_ICONS[i], T5, 2.0);
                text_vcenter(p, NAV_LABELS[i], 104.0, yy + 31.0, 31, T5, 0, 1);
            } else {
                icon(p, 62.0, yy + 15.0, NAV_ICONS[i], T4, 2.0);
                text_vcenter(p, NAV_LABELS[i], 104.0, yy + 31.0, 31, T4, 0, 0);
            }
        }
    }

    // Footer account block (key 5).
    let footer = Rect::new(44.0, 824.0, 208.0, 156.0);
    let footer_focus = focused == Some(5);
    if footer_focus {
        surface(p, footer, 16.0, FIRE);
        gloss_fire(p, footer, 16.0);
    } else if active == Some(5) {
        surface(p, footer, 16.0, with_a(T4, 0.10));
        outline(p, footer, 16.0, 2.0, with_a(T4, 0.24));
    }
    let (primary, secondary, accent) = if footer_focus {
        (T0, T0, T0)
    } else {
        (T5, T4, T4)
    };
    for (x, w) in [(56.0f32, 64.0f32), (132.0, 64.0), (208.0, 36.0)] {
        surface(p, Rect::new(x, 812.0, w, 3.0), 1.0, with_a(T2, 0.62));
    }
    tracked(p, "TORBOX", 56.0, 838.0, 13, secondary, 0, 1, 2.0);
    text(p, account_title, 56.0, 862.0, 24, primary, 0, 1);
    text(p, account_detail, 56.0, 900.0, 18, secondary, 0, 0);
    let slot = Rect::new(56.0, 936.0, 24.0, 24.0);
    outline(
        p,
        slot,
        6.0,
        2.0,
        with_a(T2, if footer_focus { 0.9 } else { 0.67 }),
    );
    surface(p, Rect::new(64.0, 944.0, 7.0, 7.0), 1.0, accent);
    text(p, "Ready", 92.0, 936.0, 18, secondary, 0, 0);

    // Top status line.
    let section = match active {
        Some(0) => "HOME",
        Some(1) => "MOVIES",
        Some(2) => "SERIES",
        Some(3) => "LIBRARY",
        Some(4) => "SEARCH",
        _ => "TORBOX",
    };
    tracked(p, section, 340.0, 42.0, 15, T4, 0, 1, 2.0);
    tracked(p, items_right, 1820.0, 42.0, 15, T4, 2, 1, 2.0);
}
