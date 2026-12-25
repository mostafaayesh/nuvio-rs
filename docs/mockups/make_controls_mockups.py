"""Renders docs/mockups/controls-*.png, the mockups for docs/PLAYBACK-CONTROLS-DESIGN.md.

    python docs/mockups/make_controls_mockups.py            # every mockup, then the contrast report
    python docs/mockups/make_controls_mockups.py resting    # only names containing "resting"

Needs Pillow and numpy. `Layer` mirrors the nuvio_ui::Painter primitives the overlay may use (rect,
rect_rimmed_w, rring, rrect, shadow_outside, grad4, text, icons::draw_svg) with the same rim and
shadow formulas as crates/gfx/shaders, onto a transparent premultiplied surface like the real one.
Nothing is blurred except the stand-in film frames, which play the part of the video plane.
Titles, times and source facts are illustrative.
"""

import math
import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
PKG = HERE.parent.parent / "pkg"
W, H = 1920, 1080
LEFT, RIGHT = 96, 1824

# ---- tokens (docs/PLAYBACK-CONTROLS-DESIGN.md section 3) -------------------------------------------

CREAM = (1.0, 0.953, 0.886)
SAND = (0.918, 0.843, 0.761)
FIRE = (1.0, 0.667, 0.298)
INK = (0.129, 0.071, 0.055)
STAR = (1.0, 0.867, 0.651)
T0 = (0.102, 0.059, 0.110)
RIM = (1.0, 0.94, 0.86)
BLACK = (0.0, 0.0, 0.0)

LINE_Y = 878
TIME_Y = 914
KEYS_Y = 968
SCRIM = [(500, 640, 0.0, 0.24), (640, 744, 0.24, 0.60), (744, 880, 0.60, 0.78), (880, 1080, 0.78, 0.88)]
SCRIM_PEEK = [(740, 840, 0.0, 0.52), (840, 900, 0.52, 0.72), (900, 1080, 0.72, 0.84)]
SCRIM_SETTLED = [(790, 900, 0.0, 0.68), (900, 1080, 0.68, 0.82)]
HDR_GAIN = 0.75
HDR_SCRIM = 0.60
DIGIT = 0.62
DISC_X = {"back": 836, "play": 960, "forward": 1084}
DISC_D = {"back": 80, "play": 96, "forward": 80}


def rgba(c, a=1.0):
    return (c[0], c[1], c[2], a)


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def scale(c, k):
    return tuple(x * k for x in c)


# ---- Painter stand-in -------------------------------------------------------------------------------


def smooth(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


@lru_cache(maxsize=None)
def font(size, bold):
    name = "appfont-display-bold.ttf" if bold else "appfont-display.ttf"
    return ImageFont.truetype(str(PKG / name), size)


@lru_cache(maxsize=None)
def cap_band(size, bold):
    _, top, _, bottom = font(size, bold).getbbox("H", anchor="ls")
    return top, bottom


def text_w(s, size, bold=True):
    return font(size, bold).getlength(s)


class Layer:
    def __init__(self, gain=1.0, with_text=True):
        self.px = np.zeros((H, W, 4), np.float32)
        self.gain = gain
        self.with_text = with_text
        self.a = 1.0
        self.runs = []

    def _box(self, x0, y0, x1, y1):
        x0, y0 = max(0, math.floor(x0)), max(0, math.floor(y0))
        x1, y1 = min(W, math.ceil(x1)), min(H, math.ceil(y1))
        if x1 <= x0 or y1 <= y0:
            return None
        ys, xs = np.mgrid[y0:y1, x0:x1].astype(np.float32)
        return (slice(y0, y1), slice(x0, x1)), xs + 0.5, ys + 0.5

    def _over(self, at, rgb_premult, alpha):
        dst = self.px[at]
        inv = 1.0 - alpha[..., None]
        dst[..., :3] = np.clip(rgb_premult, 0, 1) * self.gain + dst[..., :3] * inv
        dst[..., 3:] = alpha[..., None] + dst[..., 3:] * inv

    @staticmethod
    def _sd(xs, ys, x, y, w, h, r):
        qx = np.abs(xs - (x + w / 2)) - w / 2 + r
        qy = np.abs(ys - (y + h / 2)) - h / 2 + r
        out = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0))
        return out + np.minimum(np.maximum(qx, qy), 0) - r, qx, qy, out

    def rect(self, x, y, w, h, rad, top, bot=None, rim=None, rim_top=0.0, rim_w=1.6, clip_x=None):
        """Painter::rect, or rect_rimmed_w when `rim` is given."""
        bot = bot or top
        box = self._box(x - 2, y - 2, x + w + 2, y + h + 2)
        if box is None or w <= 0 or h <= 0:
            return
        at, xs, ys = box
        rad = min(rad, w / 2, h / 2)
        d, qx, qy, out = self._sd(xs, ys, x, y, w, h, rad)
        cover = np.clip(0.5 - d, 0, 1)
        if clip_x is not None:
            cover = cover * (xs < clip_x)
        v = np.clip((ys - y) / h, 0, 1)[..., None]
        col = np.array(top, np.float32) * (1 - v) + np.array(bot, np.float32) * v
        alpha = col[..., 3] * cover * self.a
        rgb = col[..., :3] * alpha[..., None]
        if rim:
            shape = smooth(-rim_w - 0.75, -rim_w + 0.75, d) * (1 - smooth(-0.5, 0.5, d))
            up = np.where(qy > 0, np.maximum(qy, 0) / np.maximum(out, 1e-3), (qy > qx).astype(np.float32))
            up = np.where(ys < y + h / 2, up, 0)
            r = np.clip(shape * (rim[3] + rim_top * up) * self.a, 0, 1)
            rgb = rgb + np.array(rim[:3], np.float32) * r[..., None]
            alpha = np.maximum(alpha, r)
        self._over(at, rgb, alpha)

    def disc(self, cx, cy, d, col, **kw):
        self.rect(cx - d / 2, cy - d / 2, d, d, d / 2, col, **kw)

    def ring(self, x, y, w, h, rad, width, col):
        self.rect(x, y, w, h, rad, (0, 0, 0, 0), rim=col, rim_w=width)

    def shadow_outside(self, x, y, w, h, rad, blur, off, col):
        box = self._box(x - blur, y + off - blur, x + w + blur, y + off + h + blur)
        if box is None:
            return
        at, xs, ys = box
        cut = smooth(-0.75, 0.75, self._sd(xs, ys, x, y, w, h, rad)[0])
        d = self._sd(xs, ys, x, y + off, w, h, rad)[0]
        alpha = (1 - smooth(-blur, blur, d)) * col[3] * cut * self.a
        self._over(at, np.array(col[:3], np.float32) * alpha[..., None], alpha)

    def grad_h(self, x, y, w, h, left, right):
        """Painter::grad4 with equal columns: a horizontal fade."""
        box = self._box(x, y, x + w, y + h)
        if box is None or w <= 0:
            return
        at, xs, ys = box
        cover = np.clip(np.minimum(ys + 0.5 - y, y + h + 0.5 - ys), 0, 1)
        t = np.clip((xs - x) / w, 0, 1)[..., None]
        col = np.array(left, np.float32) * (1 - t) + np.array(right, np.float32) * t
        alpha = col[..., 3] * cover * self.a
        self._over(at, col[..., :3] * alpha[..., None], alpha)

    def mask(self, m, x, y, col):
        """A white coverage mask at integer (x, y): text and icons."""
        m = np.asarray(m, np.float32) / 255.0
        h, w = m.shape
        x, y = int(round(x)), int(round(y))
        x0, y0, x1, y1 = max(x, 0), max(y, 0), min(x + w, W), min(y + h, H)
        if x1 <= x0 or y1 <= y0:
            return
        alpha = m[y0 - y : y1 - y, x0 - x : x1 - x] * col[3] * self.a
        self._over((slice(y0, y1), slice(x0, x1)), np.array(col[:3], np.float32) * alpha[..., None], alpha)

    def text(self, s, x, cy, size, col, bold=True, align=0, note=None):
        """lamplight::text_vcenter: centred on the cap band. align 0 left, 1 centre, 2 right."""
        f = font(size, bold)
        w = f.getlength(s)
        x -= w * align / 2
        top, bottom = cap_band(size, bold)
        base = cy - (top + bottom) / 2
        self.runs.append((note or s, size, bold, (x, cy + top / 2, x + w, cy - top / 2), col, self.a))
        if self.with_text and s:
            m = Image.new("L", (int(w) + size, size * 2), 0)
            ImageDraw.Draw(m).text((size // 4, size * 3 // 2), s, font=f, fill=255, anchor="ls")
            self.mask(m, x - size // 4, base - size * 3 // 2, col)
        return w

    def time(self, s, x, cy, size, col, align=0):
        """Digits in fixed cells (0.62 em), so a running clock never shuffles."""
        w = time_w(s, size)
        x -= w * align / 2
        for ch in s:
            cell = time_w(ch, size)
            self.text(ch, x + cell / 2, cy, size, col, True, 1, note=s)
            x += cell
        return w

    def icon(self, name, cx, cy, px, col):
        self.mask(icon_mask(name, int(px)), cx - px / 2, cy - px / 2, col)


def time_w(s, size):
    return sum(size * DIGIT if ch.isdigit() else text_w(ch, size) + size * 0.04 for ch in s)


# ---- icons: assets/icons/*.svg geometry, plus the two new skip marks -------------------------------


@lru_cache(maxsize=None)
def icon_mask(name, px):
    k = 8
    s = px * k / 24.0
    im = Image.new("L", (px * k, px * k), 0)
    d = ImageDraw.Draw(im)

    def dot(x, y, r):
        d.ellipse([(x - r) * s, (y - r) * s, (x + r) * s, (y + r) * s], fill=255)

    def stroke(pts, width):
        d.line([(x * s, y * s) for x, y in pts], fill=255, width=round(width * s), joint="curve")
        for x, y in (pts[0], pts[-1]):
            dot(x, y, width / 2)

    def poly(pts):
        d.polygon([(x * s, y * s) for x, y in pts], fill=255)

    def arc(cx, cy, r, a0, a1):
        n = 72
        return [
            (cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / n)), cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / n)))
            for i in range(n + 1)
        ]

    def bar(x, y, w, h, r):
        d.rounded_rectangle([x * s, y * s, (x + w) * s, (y + h) * s], radius=r * s, fill=255)

    if name == "play":
        poly([(6, 4), (20, 12), (6, 20)])
    elif name == "pause":
        bar(7, 5, 3.6, 14, 1.2)
        bar(13.4, 5, 3.6, 14, 1.2)
    elif name == "skip-back":
        stroke(arc(12, 12.8, 8.6, 270, 575), 1.9)
        poly([(12.6, 0.6), (12.6, 7.8), (7.2, 4.2)])
    elif name == "skip-forward":
        stroke(arc(12, 12.8, 8.6, 270, -35), 1.9)
        poly([(11.4, 0.6), (11.4, 7.8), (16.8, 4.2)])
    elif name == "cc":
        d.rounded_rectangle([1.3 * s, 3.3 * s, 22.7 * s, 18.7 * s], radius=4.2 * s, fill=255)
        d.rounded_rectangle([3.7 * s, 5.7 * s, 20.3 * s, 16.3 * s], radius=1.8 * s, fill=0)
        stroke([(7.5, 20.5), (11, 17.5)], 2.4)
        stroke([(6.6, 9.6), (13, 9.6)], 2.0)
        stroke([(6.6, 13), (10, 13)], 2.0)
        stroke([(14, 13), (17.4, 13)], 2.0)
    elif name == "audio":
        dot(12, 12, 2.1)
        for a0, a1, r, cx in ((137, 223, 5, 11.2), (-43, 43, 5, 12.8), (134, 226, 8.4, 11.0), (-46, 46, 8.4, 13.0)):
            stroke(arc(cx, 12, r, a0, a1), 2.4)
    elif name == "next":
        bar(16, 5, 3, 14, 0.4)
        poly([(6, 5), (16, 12), (6, 19)])
    elif name == "alert":
        stroke([(12, 3.4), (22.4, 20.6), (1.6, 20.6), (12, 3.4)], 2.2)
        stroke([(12, 10), (12, 15)], 2.2)
        dot(12, 17.8, 1.2)
    else:
        raise KeyError(name)
    return np.asarray(im.resize((px, px), Image.LANCZOS))


# ---- stand-in film frames (the video plane) --------------------------------------------------------


def _canvas(top, bottom):
    v = np.linspace(0, 1, H, dtype=np.float32)[:, None, None]
    return np.broadcast_to(np.array(top, np.float32) * (1 - v) + np.array(bottom, np.float32) * v, (H, W, 3)).copy()


def _light(img, cx, cy, rx, ry, col, k):
    ys, xs = np.mgrid[0:H, 0:W].astype(np.float32)
    img += np.exp(-(((xs - cx) / rx) ** 2 + ((ys - cy) / ry) ** 2))[..., None] * np.array(col, np.float32) * k


def _shape(img, col, blur, paint):
    m = Image.new("L", (W, H), 0)
    paint(ImageDraw.Draw(m))
    a = np.asarray(m.filter(ImageFilter.GaussianBlur(blur)), np.float32)[..., None] / 255
    img[:] = img * (1 - a) + np.array(col, np.float32) * a


def _finish(img, seed, bars=0):
    img += np.random.default_rng(seed).normal(0, 0.010, (H, W, 1)).astype(np.float32)
    img = np.clip(img, 0, 1)
    if bars:
        img[:bars] = 0
        img[H - bars :] = 0
    return img


def _figure(d, x, y, k):
    d.ellipse([x - 62 * k, y - 170 * k, x + 62 * k, y - 8 * k], fill=255)
    d.rectangle([x - 34 * k, y - 40 * k, x + 34 * k, y + 60 * k], fill=255)
    d.polygon(
        [(x - 40 * k, y + 20 * k), (x + 40 * k, y + 20 * k), (x + 190 * k, y + 90 * k), (x + 236 * k, y + 700 * k),
         (x - 236 * k, y + 700 * k), (x - 190 * k, y + 90 * k)], fill=255)


@lru_cache(maxsize=None)
def scene_harbour():
    """2.39:1, night, blue: someone at a rain-lit window above a harbour."""
    rng = np.random.default_rng(4)
    img = _canvas((0.012, 0.03, 0.075), (0.02, 0.055, 0.12))
    _light(img, 1330, 520, 760, 300, (0.10, 0.33, 0.72), 0.75)
    _light(img, 1480, 470, 260, 150, (0.35, 0.62, 0.95), 0.45)
    for _ in range(46):
        x, y, r = rng.uniform(620, 1920), rng.normal(520, 95), rng.uniform(10, 44)
        warm = rng.random() < 0.10
        col = (0.75, 0.55, 0.32) if warm else (0.24 + rng.random() * 0.2, 0.55 + rng.random() * 0.2, 0.95)
        m = Image.new("L", (W, H), 0)
        ImageDraw.Draw(m).ellipse([x - r, y - r, x + r, y + r], fill=255)
        a = np.asarray(m.filter(ImageFilter.GaussianBlur(3.5)), np.float32)[..., None] / 255
        img += a * np.array(col, np.float32) * rng.uniform(0.08, 0.34)
    for _ in range(26):
        x, w = rng.uniform(760, 1900), rng.uniform(3, 10)
        _light(img, x, 760, w * 3, 110, (0.2, 0.5, 0.9), rng.uniform(0.05, 0.22))
    _shape(img, (0.16, 0.34, 0.62), 9, lambda d: _figure(d, 566, 470, 1.32))
    _shape(img, (0.012, 0.022, 0.045), 7, lambda d: _figure(d, 552, 476, 1.32))
    return _finish(img, 1, bars=138)


@lru_cache(maxsize=None)
def scene_whiteout():
    """16:9, daylight whiteout, one red coat: the worst case for contrast."""
    img = _canvas((0.80, 0.84, 0.88), (0.97, 0.97, 0.98))
    _light(img, 700, 330, 700, 200, (0.12, 0.11, 0.09), 1.0)
    _shape(img, (0.74, 0.79, 0.85), 26, lambda d: d.polygon(
        [(0, 560), (320, 470), (700, 545), (1100, 440), (1500, 530), (1920, 470), (1920, 640), (0, 640)], fill=255))
    _shape(img, (0.93, 0.94, 0.96), 10, lambda d: d.rectangle([0, 610, W, H], fill=255))
    _shape(img, (0.62, 0.66, 0.74), 14, lambda d: d.polygon([(1262, 700), (1300, 694), (1660, 806), (1560, 812)], fill=255))
    _shape(img, (0.70, 0.09, 0.10), 2.2, lambda d: d.polygon(
        [(1262, 520), (1302, 520), (1326, 552), (1332, 640), (1234, 640), (1240, 552)], fill=255))
    _shape(img, (0.13, 0.10, 0.12), 2.2, lambda d: (
        d.ellipse([1264, 478, 1300, 522], fill=255), d.rectangle([1252, 638, 1276, 704], fill=255),
        d.rectangle([1290, 638, 1314, 704], fill=255)))
    return _finish(img, 2)


@lru_cache(maxsize=None)
def scene_greenhouse():
    """16:9, dim green interior, for the series and unknown-length mockups."""
    rng = np.random.default_rng(9)
    img = _canvas((0.03, 0.075, 0.055), (0.012, 0.03, 0.024))
    _light(img, 1240, 330, 620, 330, (0.22, 0.58, 0.36), 0.78)
    for i in range(7):
        x = 640 + i * 190
        _shape(img, (0.02, 0.055, 0.04), 7, lambda d, x=x: d.rectangle([x, 0, x + 13, 640], fill=255))
    _shape(img, (0.02, 0.055, 0.04), 7, lambda d: d.rectangle([600, 300, W, 312], fill=255))
    for _ in range(60):
        x, y, a, n = rng.uniform(0, W), rng.uniform(560, 820), rng.uniform(-1.2, 1.2), rng.uniform(120, 330)
        tip = (x + n * math.sin(a), y - n * math.cos(a))
        shade = rng.uniform(0.02, 0.10)
        _shape(img, (shade * 0.5, shade * 1.3, shade * 0.8), rng.uniform(3, 11), lambda d: d.polygon(
            [(x - 24, y), tip, (x + 24, y + 10), (x, y + 260)], fill=255))
    _shape(img, (0.012, 0.026, 0.02), 6, lambda d: _figure(d, 1430, 470, 0.92))
    return _finish(img, 3)


def extract_accent(img):
    """Port of lamplight::extract_accent: the tint is taken from the picture, not picked by hand."""
    px = img.reshape(-1, 3)[:: max(1, H * W // 6000)]
    hi, lo = px.max(1), px.min(1)
    d, sat = hi - lo, (hi - lo) / np.maximum(hi, 1e-6)
    r, g, b = px.T
    dd = np.maximum(d, 1e-6)
    hue = np.where(hi == r, (60 * (g - b) / dd) % 360, np.where(hi == g, 60 * (b - r) / dd + 120, 60 * (r - g) / dd + 240))
    keep = (hi >= 0.15) & (sat >= 0.18)
    bins, weight = (hue // 30).astype(int) % 12, sat * sat * hi * keep
    best = np.bincount(bins, weight, 12).argmax()
    sel = bins == best
    c = (px[sel] * weight[sel, None]).sum(0) / weight[sel].sum()
    return bright((c - c.min()) / (c.max() - c.min()))


def bright(c, sat=0.86):
    c = np.asarray(c, float)
    c = (c - c.min()) / max(c.max() - c.min(), 1e-6)
    return tuple(1 - sat + sat * c)


# ---- overlay parts ---------------------------------------------------------------------------------


def glass_cols(tint):
    top = mix((0.20, 0.12, 0.18), scale(tint, 0.62), 0.42)
    bot = mix((0.10, 0.06, 0.11), scale(tint, 0.40), 0.36)
    return top, bot


def glass(p, x, y, w, h, rad, tint, a_top=0.80, a_bot=0.88):
    top, bot = glass_cols(tint)
    p.shadow_outside(x, y, w, h, rad, 26, 10, rgba((0.008, 0.02, 0.035), 0.42))
    p.rect(x, y, w, h, rad, rgba(top, a_top), rgba(bot, a_bot), rim=rgba(RIM, 0.14), rim_top=0.34)


def scrim(p, steps):
    """Exact black, so the gain and the straighten pass both leave it alone. HDR lets less through."""
    k = HDR_SCRIM if p.gain < 1 else 1.0
    for y0, y1, a0, a1 in steps:
        a0, a1 = 1 - (1 - a0) * k if a0 else 0.0, 1 - (1 - a1) * k
        p.rect(0, y0, W, y1 - y0, 0, rgba(BLACK, a0), rgba(BLACK, a1))


def clock(s):
    s = int(max(0, s))
    return f"{s // 3600}:{s // 60 % 60:02}:{s % 60:02}" if s >= 3600 else f"{s // 60}:{s % 60:02}"


def heading(p, title, facts, now, ends):
    p.text(title, LEFT, 774, 56, rgba(CREAM))
    p.text(facts, LEFT, 828, 28, rgba(SAND), False)
    w = p.text(ends, RIGHT, 828, 28, rgba(CREAM), True, 2) if ends else -28
    p.text(now, RIGHT - w - 28, 828, 28, rgba(SAND), False, 2)


def times(p, elapsed, left):
    p.time(elapsed, LEFT, TIME_Y, 30, rgba(CREAM))
    w = p.text(" left", RIGHT, TIME_Y, 30, rgba(SAND), False, 2)
    p.time(left, RIGHT - w, TIME_Y, 30, rgba(SAND), 2)


def lamp(p, x, lit=1.0, y=LINE_Y):
    """The playhead when the arrows move it: Fire disc, dark gap, glow, bright core."""
    p.shadow_outside(x - 19, y - 19, 38, 38, 19, 34, 0, rgba(FIRE, 0.46 * lit))
    p.disc(x, y, 50, rgba(T0, 0.92))
    p.disc(x, y, 38, rgba(mix(scale(FIRE, 0.42), FIRE, lit)))
    p.disc(x, y, 14, rgba(mix(scale(STAR, 0.5), (1.0, 0.95, 0.84), lit)))


def bead(p, x, y=LINE_Y, a=1.0):
    p.disc(x, y, 32, rgba(T0, 0.92 * a))
    p.disc(x, y, 22, rgba(CREAM, a))


def lit(p, x0, x1, t, h, a=1.0):
    """Elapsed fill: brightest at the playhead, falling away behind it. Round cap, then one grad4."""
    r = h // 2
    x1 = round(x1)
    if x1 - x0 <= h:
        p.rect(x0, t, h, h, r, rgba(CREAM, 0.94 * a))
        return
    p.rect(x0, t, 4 * h, h, r, rgba(CREAM, 0.40 * a), clip_x=x0 + r)
    p.grad_h(x0 + r, t, x1 - x0 - r, h, rgba(CREAM, 0.40 * a), rgba(CREAM, 0.94 * a))


def line(p, tint, at, buffered=None, focused=False, target=None, glow=1.0, sweep=None, thin=False, x0=LEFT, x1=RIGHT, y=LINE_Y):
    """The timeline. `at`, `buffered`, `target` and `sweep` are fractions of the length."""
    h = 6 if thin else 22 if focused or target is not None else 14
    top, bot = glass_cols(tint)
    w, r, t = x1 - x0, h / 2, y - h / 2
    a = 0.60 if thin else 1.0
    if not thin:
        p.shadow_outside(x0, t, w, h, r, 14, 3, rgba((0.008, 0.02, 0.035), 0.40))
    p.rect(x0, t, w, h, r, rgba(mix(bot, top, 0.6), 0.86 * a), rgba(top, 0.86 * a), rim=rgba(RIM, 0.24 * a), rim_top=0.0, rim_w=1.4)
    px = x0 + w * at
    if buffered:
        p.rect(x0, t, w * buffered, h, r, rgba(CREAM, 0.26 * a))
    if sweep is not None:
        cx = round(px + (x1 - px) * sweep)
        half = 150
        p.grad_h(max(px, cx - half), t + 1, min(half, cx - px), h - 2, rgba(CREAM, 0.0), rgba(CREAM, 0.62))
        p.grad_h(cx, t + 1, min(half, x1 - r - cx), h - 2, rgba(CREAM, 0.62), rgba(CREAM, 0.0))
    lit(p, x0, px, t, h, a)
    if target is not None:
        tx = x0 + w * target
        lo, hi = min(px, tx), max(px, tx)
        if tx > px:
            p.rect(lo, t, hi - lo, h, 0, rgba(FIRE, 0.62))
        else:
            p.rect(lo, t, hi - lo, h, 0, rgba(mix(T0, FIRE, 0.30), 0.86))
        p.rect(px - 7, y - 21, 14, 42, 7, rgba(T0, 0.92))
        p.rect(px - 3, y - 17, 6, 34, 3, rgba(CREAM))
        lamp(p, tx, glow, y)
        return tx
    if thin:
        p.disc(px, y, 16, rgba(CREAM, 0.85))
    elif focused:
        warm = round(min(220, px - x0 - r))
        p.grad_h(round(px) - warm, t, warm, h, rgba(FIRE, 0.0), rgba(FIRE, 1.0))
        lamp(p, px, glow, y)
    else:
        bead(p, px, y)
    return px


def readout(p, tint, x, big, small):
    """Time plate above the lamp. Follows it, but stops at the safe margins."""
    tw, sw = time_w(big, 46), text_w(small, 28, True) if small else 0
    w = 34 + tw + (18 + sw if small else 0) + 34
    left = min(max(x - w / 2, LEFT), RIGHT - w)
    glass(p, left, 760, w, 78, 28, tint, 0.92, 0.95)
    p.time(big, left + 34, 799, 46, rgba(CREAM))
    if small:
        p.text(small, left + 34 + tw + 18, 800, 28, rgba(SAND))


def key_disc(p, kind, cx, cy, d, state, paused):
    """state: rest, focus, press or off."""
    lit = state in ("focus", "press")
    d = d + 8 if state == "focus" else d - 2 if state == "press" else d
    if lit:
        p.shadow_outside(cx - d / 2, cy - d / 2, d, d, d / 2, 30, 5, rgba(FIRE, 0.36))
        p.disc(cx, cy, d, rgba(mix(FIRE, (1, 1, 1), 0.10)), bot=rgba(FIRE), rim=rgba((1.0, 0.94, 0.86), 0.12), rim_top=0.40)
    else:
        wash = 0.17 if kind == "play" else 0.10
        p.disc(cx, cy, d, rgba(RIM, wash if state != "off" else 0.04), bot=rgba(RIM, wash * 0.62 if state != "off" else 0.03))
    col = rgba(INK) if lit else rgba(CREAM, 0.34 if state == "off" else 1.0)
    if kind == "play":
        p.icon("play" if paused else "pause", cx + (2 if paused else 0), cy, 56, col)
    else:
        p.icon("skip-" + kind, cx, cy - 1, 60, col)
        p.text("10" if kind == "back" else "30", cx, cy + 2, 24, col, True, 1)


def transport(p, tint, focus, paused, off=(), cx=960, cy=KEYS_Y):
    glass(p, cx - 184, cy - 60, 368, 120, 60, tint)
    for kind in ("back", "play", "forward"):
        state = "off" if kind in off else "focus" if kind == focus else "rest"
        key_disc(p, kind, cx + DISC_X[kind] - 960, cy, DISC_D[kind], state, paused)


def extras(p, tint, items, focus):
    """Right-aligned track buttons. The focused one opens leftwards into its name."""
    x = RIGHT
    for icon, label in reversed(items):
        w = 72 + 14 + text_w(label, 28) + 18 if label == focus else 72
        x -= w
        if label == focus:
            p.shadow_outside(x, KEYS_Y - 36 + 4, w, 72, 36, 30, 5, rgba(FIRE, 0.36))
            p.rect(x, KEYS_Y - 32, w, 72, 36, rgba(mix(FIRE, (1, 1, 1), 0.10)), rgba(FIRE), rim=rgba(RIM, 0.12), rim_top=0.4)
            p.text(label, x + 66, KEYS_Y + 4, 28, rgba(INK))
        else:
            glass(p, x, KEYS_Y - 32, 72, 72, 36, tint)
        p.icon(icon, x + 36, KEYS_Y + 4, 36, rgba(INK) if label == focus else rgba(CREAM))
        x -= 16


def status(p, s, icon=None, y=972, detail=None):
    x = LEFT
    if icon:
        p.icon(icon, x + 15, y, 34, rgba(STAR if icon == "alert" else CREAM))
        x += 44
    x += p.text(s, x, y, 28, rgba(CREAM))
    if detail:
        p.text(detail, x + 14, y, 28, rgba(SAND), False)


# ---- screens ---------------------------------------------------------------------------------------

LENGTH = 2 * 3600 + 35 * 60 + 11
AT = 3600 + 12 * 60 + 40
MOVIE = ("Low Water", "2024  ·  4K  ·  Dolby Vision  ·  Atmos  ·  62.1 GB", "9:07", "Ends 10:30")
SHOW = ("Glasshouse", "S1 E4  ·  The Quiet Hour  ·  4K  ·  HDR10", "9:07", "Ends about 9:30")
SNOW = ("The Whiteout", "2023  ·  4K  ·  HDR10  ·  DTS-HD  ·  48.6 GB", "9:07", "Ends 10:30")


def movie(focus, paused, state=None, off=(), about=MOVIE):
    def draw(p, tint):
        scrim(p, SCRIM)
        heading(p, *about)
        line(p, tint, AT / LENGTH, 0.56, focused=focus == "line")
        times(p, clock(AT), clock(LENGTH - AT))
        transport(p, tint, focus, paused, off)
        if state:
            status(p, *state)
        elif paused:
            status(p, "Paused", "pause")

    return draw


def hints(p, pairs, cy=978):
    """Remote keys and what they do now, centred where the transport was."""
    x = 960 - (sum(text_w(k, 28) + 12 + text_w(v, 28, False) for k, v in pairs) + 56 * (len(pairs) - 1)) / 2
    for k, v in pairs:
        x += p.text(k, x, cy, 28, rgba(CREAM)) + 12
        x += p.text(v, x, cy, 28, rgba(SAND), False) + 56


def scrubbing(p, tint):
    scrim(p, SCRIM)
    to = AT + 18 * 60 + 20
    x = line(p, tint, AT / LENGTH, 0.56, target=to / LENGTH)
    readout(p, tint, x, clock(to), "+18:20")
    times(p, clock(AT), clock(LENGTH - to))
    hints(p, (("OK", "Jump here"), ("Back", f"Stay at {clock(AT)}")))


def peek(p, tint):
    scrim(p, SCRIM_PEEK)
    to = AT + 60
    x = line(p, tint, AT / LENGTH, 0.56, target=to / LENGTH)
    readout(p, tint, x, clock(to), "+1:00")
    times(p, clock(AT), clock(LENGTH - to))


def paused_rest(p, tint):
    scrim(p, SCRIM_SETTLED)
    line(p, tint, AT / LENGTH, thin=True, y=962)
    p.icon("pause", LEFT + 15, 918, 34, rgba(CREAM, 0.9))
    w = p.text("Paused", LEFT + 44, 918, 28, rgba(CREAM, 0.9))
    p.text("Low Water", LEFT + 44 + w + 18, 918, 28, rgba(SAND, 0.9), False)
    p.time(clock(AT), LEFT, 1000, 28, rgba(CREAM, 0.9))
    wl = p.text(" left", RIGHT, 1000, 28, rgba(SAND, 0.9), False, 2)
    p.time(clock(LENGTH - AT), RIGHT - wl, 1000, 28, rgba(SAND, 0.9), 2)


def unknown(p, tint):
    """No length: the line becomes a tape that runs under a fixed lamp, 1 px a second."""
    scrim(p, SCRIM)
    at, fixed = 31 * 60 + 20, 960
    heading(p, *SHOW)
    top, bot = glass_cols(tint)
    h, t = 22, LINE_Y - 11
    glass_col = mix(bot, top, 0.7)
    p.rect(LEFT + 300, t, 1428 - 300, h, 0, rgba(glass_col, 0.86))
    p.grad_h(LEFT, t, 300, h, rgba(glass_col, 0.0), rgba(glass_col, 0.86))
    p.grad_h(RIGHT - 300, t, 300, h, rgba(glass_col, 0.86), rgba(glass_col, 0.0))
    p.rect(fixed, t, 210, h, 0, rgba(CREAM, 0.26))
    p.grad_h(LEFT, t, fixed - LEFT, h, rgba(CREAM, 0.0), rgba(CREAM, 0.94))
    for m in range(at // 60 - 15, at // 60 + 16):
        x = fixed + m * 60 - at
        if m < 0 or not LEFT < x < RIGHT or abs(x - fixed) < 34:
            continue
        fade = min(1.0, (x - LEFT) / 300, (RIGHT - x) / 300)
        big = m % 5 == 0
        ink = rgba(INK, 0.62 * fade) if x < fixed and x > 420 else rgba(CREAM, 0.5 * fade) if x < fixed else rgba(CREAM, 0.60 * fade)
        p.rect(x - 1.5, t + (3 if big else 7), 3, 16 if big else 8, 1.5, ink)
        if big and fade > 0.55 and not 730 < x < 1190:
            p.time(clock(m * 60), x, TIME_Y, 26, rgba(SAND), 1)
    warm = 220
    p.grad_h(fixed - warm, t, warm, h, rgba(FIRE, 0.0), rgba(FIRE, 1.0))
    lamp(p, fixed)
    p.time(clock(at), fixed, 826, 38, rgba(CREAM), 1)
    transport(p, tint, None, False)


def buffering(p, tint):
    scrim(p, SCRIM_PEEK)
    line(p, tint, AT / LENGTH, AT / LENGTH + 0.004, sweep=0.42)
    times(p, clock(AT), clock(LENGTH - AT))
    status(p, "Loading", detail="40%")


def series(p, tint):
    scrim(p, SCRIM)
    heading(p, *SHOW[:3], "Ends 9:30")
    length, at = 54 * 60 + 8, 31 * 60 + 20
    line(p, tint, at / length, 0.71)
    times(p, clock(at), clock(length - at))
    transport(p, tint, None, False)
    extras(p, tint, [("audio", "Audio"), ("cc", "Subtitles"), ("next", "Next episode")], "Subtitles")


def states(p, _):
    blue, red = extract_accent(scene_harbour()), extract_accent(scene_whiteout())
    green, dusk = extract_accent(scene_greenhouse()), FIRE
    p.rect(0, 0, W, H, 0, rgba((0.050 + blue[0] * 0.05, 0.028 + blue[1] * 0.05, 0.052 + blue[2] * 0.05)), rgba((0.02, 0.011, 0.024)))
    p.text("Playback controls", LEFT, 84, 52, rgba(CREAM))
    p.text("one line, one lamp, three keys", 610, 88, 28, rgba(SAND), False)

    p.text("Keys", LEFT, 168, 30, rgba(CREAM))
    for i, name in enumerate(("rest", "focus", "press", "off")):
        cy = 236 + i * 122
        p.text({"rest": "Resting", "focus": "Focused", "press": "Pressed", "off": "Unavailable"}[name], LEFT, cy, 26, rgba(SAND), False)
        for j, (kind, paused) in enumerate((("back", False), ("play", False), ("play", True), ("forward", False))):
            key_disc(p, kind, 330 + j * 124, cy, DISC_D[kind], name, paused)

    x0, x1 = 900, RIGHT
    p.text("The line", x0, 168, 30, rgba(CREAM))
    rows = [
        ("Arrows elsewhere", dict(at=0.46, buffered=0.56)),
        ("Arrows on the line", dict(at=0.46, buffered=0.56, focused=True)),
        ("Moving forward", dict(at=0.46, buffered=0.56, target=0.62)),
        ("Moving back", dict(at=0.46, buffered=0.56, target=0.33)),
        ("Seek sent, waiting", dict(at=0.46, buffered=0.56, target=0.62, glow=0.35)),
        ("Loading", dict(at=0.46, buffered=0.47, sweep=0.5)),
        ("Paused, settled", dict(at=0.46, thin=True)),
    ]
    for i, (label, kw) in enumerate(rows):
        y = 232 + i * 64
        p.text(label, x0, y, 26, rgba(SAND), False)
        line(p, blue, x0=x0 + 270, x1=x1, y=y, **kw)

    p.text("Tint, taken from each title's artwork", LEFT, 716, 30, rgba(CREAM))
    for i, (label, tint) in enumerate((("Low Water", blue), ("The Whiteout", red), ("Glasshouse", green), ("No artwork", dusk))):
        cx = LEFT + 184 + i * 453
        transport(p, tint, "play", False, cx=cx, cy=812)
        p.text(label, cx, 902, 26, rgba(SAND), False, 1)

    p.text("Status", LEFT, 984, 30, rgba(CREAM))
    x = LEFT + 150
    for icon, s in (("pause", "Paused"), (None, "Starting"), (None, "Loading  40%"), ("alert", "Couldn't pause"), ("alert", "Couldn't jump. Still at 1:12:40")):
        if icon:
            p.icon(icon, x + 15, 984, 34, rgba(STAR if icon == "alert" else CREAM))
            x += 44
        x += p.text(s, x, 984, 28, rgba(CREAM)) + 56


SCREENS = {
    "resting": (scene_harbour, movie("play", True)),
    "focus-back": (scene_harbour, movie("back", False)),
    "focus-play-pause": (scene_whiteout, movie("play", False, about=SNOW)),
    "focus-forward": (scene_harbour, movie("forward", False)),
    "focus-timeline": (scene_harbour, movie("line", False)),
    "scrubbing": (scene_harbour, scrubbing),
    "seek-peek": (scene_harbour, peek),
    "paused-settled": (scene_harbour, paused_rest),
    "unknown-duration": (scene_greenhouse, unknown),
    "buffering": (scene_harbour, buffering),
    "error": (scene_whiteout, movie("play", False, ("Couldn't pause", "alert", 972, "Try again"), about=SNOW)),
    "tracks-later": (scene_greenhouse, series),
    "states": (scene_harbour, states),
}


def render(name):
    scene, draw = SCREENS[name]
    frame = scene()
    tint = extract_accent(frame)
    p = Layer()
    draw(p, tint)
    out = p.px[..., :3] + frame * (1 - p.px[..., 3:])
    path = HERE / f"controls-{name}.png"
    Image.fromarray((np.clip(out, 0, 1) * 255 + 0.5).astype(np.uint8)).save(path, optimize=True)
    print(f"{path.name}  tint #{''.join(f'{round(c * 255):02X}' for c in tint)}")


# ---- contrast --------------------------------------------------------------------------------------


def luminance(c):
    c = np.clip(np.asarray(c, float), 0, 1)
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return lin @ np.array([0.2126, 0.7152, 0.0722])


def contrast_report(gain):
    """Every string over a full-white video frame, against the lightest 3% of what is behind it."""
    print(f"\ncontrast over a full-white frame, overlay gain {gain:.2f}")
    for name, (scene, draw) in SCREENS.items():
        if name == "states":
            continue
        p = Layer(gain, with_text=False)
        draw(p, extract_accent(scene()))
        under = p.px[..., :3] + 1.0 * (1 - p.px[..., 3:])
        worst = {}
        for label, size, bold, (x0, y0, x1, y1), col, a in p.runs:
            patch = under[max(0, int(y0)) : int(y1) + 1, max(0, int(x0)) : int(x1) + 1].reshape(-1, 3)
            if not len(patch):
                continue
            lum = luminance(patch)
            back = patch[np.argsort(lum)[-max(1, len(lum) * 3 // 100)]]
            ink = np.array(col[:3]) * gain * col[3] * a + back * (1 - col[3] * a)
            hi, lo = sorted((float(luminance(ink)), float(luminance(back))), reverse=True)
            ratio = (hi + 0.05) / (lo + 0.05)
            if ratio < worst.get(label, (99,))[0]:
                worst[label] = (ratio, size)
        low = sorted(worst.items(), key=lambda kv: kv[1][0])[:3]
        print(f"  {name:18}" + "   ".join(f"{r:4.1f} {label[:26]!r} {size}px" for label, (r, size) in low))


if __name__ == "__main__":
    want = sys.argv[1:]
    for key in SCREENS:
        if not want or any(w in key for w in want):
            render(key)
    if not want:
        contrast_report(1.0)
        contrast_report(HDR_GAIN)
