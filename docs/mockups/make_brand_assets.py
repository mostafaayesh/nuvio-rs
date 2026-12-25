"""Renders Nuvio's icon, splash and transition storyboard (docs/BRAND-TRANSITIONS.md).

    python docs/mockups/make_brand_assets.py            # everything
    python docs/mockups/make_brand_assets.py assets     # only docs/mockups/brand/
    python docs/mockups/make_brand_assets.py check      # sizes and app handoff against pkg/, writes nothing

Needs Pillow and numpy. The mark is pure geometry on an 80-unit grid, so every icon except the 130px
one lands on whole pixels. The other four letters are National Park Bold (pkg/appfont-display-bold.ttf,
OFL). No randomness and no timestamps: the same Pillow gives the same bytes.

The storyboard runs the timings from the document through `Pen`, a stand-in for nuvio_ui::Painter with
the same alpha / translate / rgb cascade. Its titles, artwork and film frame are invented.
"""

import math
import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
PKG = HERE.parent.parent / "pkg"
OUT = HERE / "brand"
W, H = 1920, 1080


def rgb(value):
    return tuple(int(value[i : i + 2], 16) / 255 for i in (1, 3, 5))


CREAM, SAND, DUST = rgb("#FFF3E2"), rgb("#EAD7C2"), rgb("#C6B19E")
FIRE = (1.0, 0.667, 0.298)
INK = (0.129, 0.071, 0.055)
RIM = (1.0, 0.94, 0.86)

# ---- the mark -----------------------------------------------------------------------------------

GRID = 80  # icon side in units; 1 unit = 12.8 on the 1024 design grid
MARK_W, MARK_H = 50, 46
MARK_AT = (15, 17)
STEM = 11
ARCH = (25, 25, 25, 14)  # centre x, centre y, outer radius, inner radius
LAMP = (25, 36, 10)  # centre x, centre y, radius

# Light falls off in hard steps, measured from the lamp's centre in units.
REACH = [29, 44, 70, 102, 150]
LIGHT = [CREAM, SAND, DUST, rgb("#967F6E"), rgb("#6A554A"), rgb("#43342E")]

ICONS = {"icon.png": 80, "largeIcon.png": 130, "icon160.png": 160, "icon320.png": 320, "icon400.png": 400}

# ---- the splash -----------------------------------------------------------------------------------

UNIT = 4  # splash pixels per unit
WORD_TOP = 448
LETTERS = [("u", 0.084), ("v", 0.060), ("\u0131", 0.066), ("o", 0.084)]  # ink gap before it, in em
X_HEIGHT = 0.540  # National Park Bold lowercase, overshoot included
BELOW = 0.010
EM = MARK_H * UNIT / X_HEIGHT
OVERSAMPLE = 8


def cover(d):
    return np.clip(0.5 - d, 0.0, 1.0)


def sd_box(x, y, bx, by, bw, bh, r):
    qx = np.abs(x - (bx + bw / 2)) - bw / 2 + r
    qy = np.abs(y - (by + bh / 2)) - bh / 2 + r
    return np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r


def n_cover(x, y, u, ox, oy):
    """Coverage of the letter n: a stem, half a ring and a leg that starts inside the ring."""
    s = STEM * u
    stem = cover(sd_box(x, y, ox, oy, s, MARK_H * u, s / 2))
    ax, ay, ro, ri = (v * u for v in ARCH)
    d = np.hypot(x - ox - ax, y - oy - ay)
    arch = cover(d - ro) * cover(ri - d) * cover(y - oy - ay)
    top = ay - s / 2
    leg = cover(sd_box(x, y, ox + MARK_W * u - s, oy + top, s, MARK_H * u - top, s / 2))
    return np.maximum(np.maximum(stem, arch), leg)


def lit(x, y, u, ox, oy):
    """The colour lamplight gives a surface at each pixel."""
    d = np.hypot(x - ox - LAMP[0] * u, y - oy - LAMP[1] * u)
    out = np.broadcast_to(np.array(LIGHT[-1]), (*d.shape, 3)).copy()
    for reach, tone in zip(reversed(REACH), reversed(LIGHT[:-1])):
        c = cover(d - reach * u)[..., None]
        out = out * (1 - c) + np.array(tone) * c
    return out


def lamp_cover(x, y, u, ox, oy):
    return cover(np.hypot(x - ox - LAMP[0] * u, y - oy - LAMP[1] * u) - LAMP[2] * u)


def pixels(w, h):
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float64)
    return xs + 0.5, ys + 0.5


def to_image(px):
    return Image.fromarray((np.clip(px, 0, 1) * 255 + 0.5).astype(np.uint8), "RGB")


def icon(size):
    u = size / GRID
    x, y = pixels(size, size)
    ox, oy = MARK_AT[0] * u, MARK_AT[1] * u
    px = lit(x, y, u, ox, oy) * n_cover(x, y, u, ox, oy)[..., None]
    c = lamp_cover(x, y, u, ox, oy)[..., None]
    return to_image(px * (1 - c) + np.array(FIRE) * c)


@lru_cache(maxsize=1)
def word():
    """Splash letter boxes [(char, x0, x1)] in whole pixels and one coverage mask for the frame."""
    font = ImageFont.truetype(str(PKG / "appfont-display-bold.ttf"), round(EM * OVERSAMPLE))
    glyphs, total = [], MARK_W * UNIT
    for char, gap in LETTERS:
        left, _, right, _ = font.getbbox(char, anchor="ls")
        pad = OVERSAMPLE
        cell = Image.new("L", (right - left + 4 * pad, round(EM * OVERSAMPLE)))
        ImageDraw.Draw(cell).text((2 * pad, round(EM * 0.8 * OVERSAMPLE)), char, font=font, fill=255, anchor="ls")
        ink = cell.getbbox()
        glyphs.append((char, gap * EM, cell.crop(ink), ink[3] - round(EM * 0.8 * OVERSAMPLE)))
        total += gap * EM + (ink[2] - ink[0]) / OVERSAMPLE
    x0 = round((W - total) / 2)
    band_h = (MARK_H * UNIT + 16) * OVERSAMPLE
    band = Image.new("L", (W * OVERSAMPLE, band_h))
    baseline = (8 + MARK_H * UNIT - BELOW * EM) * OVERSAMPLE
    boxes, x = [("n", x0, x0 + MARK_W * UNIT)], float(x0 + MARK_W * UNIT)
    for char, gap, ink, below in glyphs:
        x += gap
        at = round(x * OVERSAMPLE)
        band.paste(ink, (at, round(baseline + below) - ink.height))
        x = (at + ink.width) / OVERSAMPLE
        boxes.append((char, math.floor(at / OVERSAMPLE), math.ceil(x)))
    small = np.asarray(band, np.float64).reshape(band_h // OVERSAMPLE, OVERSAMPLE, W, OVERSAMPLE).mean((1, 3)) / 255
    mask = np.zeros((H, W))
    mask[WORD_TOP - 8 : WORD_TOP - 8 + small.shape[0]] = small
    return boxes, mask


def lamp_rect():
    x0 = word()[0][0][1]
    d = 2 * LAMP[2] * UNIT
    return (x0 + LAMP[0] * UNIT - d // 2, WORD_TOP + LAMP[1] * UNIT - d // 2, d, d)


def word_rects():
    """The splash art as (letter, x, y, w, h) quads that never include the lamp: what the app draws."""
    boxes = word()[0]
    top, bottom = WORD_TOP - 2, WORD_TOP + MARK_H * UNIT + 4
    x0, x1 = boxes[0][1], boxes[0][2]
    lx, ly, lw, _ = lamp_rect()
    lx, ly, lw = lx - 2, ly - 2, lw + 4
    out = [("n", x0, top, x1 - x0, ly - top), ("n", x0, ly, lx - x0, bottom - ly)]
    out.append(("n", lx + lw, ly, x1 - lx - lw, bottom - ly))
    return out + [(c, a, top, b - a, bottom - top) for c, a, b in boxes[1:]]


@lru_cache(maxsize=2)
def splash_px(with_lamp=True):
    x, y = pixels(W, H)
    boxes, mask = word()
    ox, oy = boxes[0][1], WORD_TOP
    px = lit(x, y, UNIT, ox, oy) * np.maximum(mask, n_cover(x, y, UNIT, ox, oy))[..., None]
    if with_lamp:
        c = lamp_cover(x, y, UNIT, ox, oy)[..., None]
        px = px * (1 - c) + np.array(FIRE) * c
    return px


def icon_svg():
    k = 1024 / GRID
    hexed = lambda c: "#" + "".join(f"{round(v * 255):02X}" for v in c)
    f = lambda v: f"{v:g}"
    ox, oy = MARK_AT
    s, (ax, ay, ro, ri) = STEM, ARCH
    lx, ly, lr = LAMP
    clip = (
        f'<rect x="0" y="0" width="{s}" height="{MARK_H}" rx="{s / 2}"/>'
        f'<path d="M{ax - ro} {ay}A{ro} {ro} 0 0 1 {ax + ro} {ay}V{MARK_H - s / 2}'
        f"A{s / 2} {s / 2} 0 0 1 {ax + ri} {MARK_H - s / 2}V{ay}"
        f'A{ri} {ri} 0 0 0 {ax - ri} {ay}Z"/>'
    )
    bands = "".join(
        f'<circle cx="{lx}" cy="{ly}" r="{r}" fill="{hexed(c)}"/>' for r, c in ((REACH[1], LIGHT[1]), (REACH[0], LIGHT[0]))
    )
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">\n'
        f'  <defs><clipPath id="n">{clip}</clipPath></defs>\n'
        '  <rect width="1024" height="1024" fill="#000000"/>\n'
        f'  <g transform="scale({f(k)}) translate({ox} {oy})">\n'
        f'    <g clip-path="url(#n)"><rect width="{MARK_W}" height="{MARK_H}" fill="{hexed(LIGHT[2])}"/>{bands}</g>\n'
        f'    <circle cx="{lx}" cy="{ly}" r="{lr}" fill="{hexed(FIRE)}"/>\n'
        "  </g>\n</svg>\n"
    )


def write_assets():
    OUT.mkdir(exist_ok=True)
    for name, size in ICONS.items():
        icon(size).save(OUT / name, optimize=True)
    icon(1024).save(OUT / "icon-master.png", optimize=True)
    to_image(splash_px()).save(OUT / "splash.png", optimize=True)
    (OUT / "icon-master.svg").write_text(icon_svg(), encoding="utf-8", newline="\n")


def check():
    """Sizes match what pkg/ ships, and the app's primitives rebuild splash.png."""
    bad = 0
    for name in [*ICONS, "splash.png"]:
        new, old = Image.open(OUT / name), Image.open(PKG / name)
        same = new.size == old.size and new.mode == old.mode
        bad += not same
        print(f"{'ok ' if same else 'BAD'} {name:14} {new.size} {new.mode}  pkg {old.size} {old.mode}")
    art = np.asarray(Image.open(OUT / "splash.png"), np.int32)
    pen = Pen()
    draw_word(pen, art / 255, lambda _: 1.0)
    pen.rect(*lamp_rect(), 2 * LAMP[2] * UNIT / 2, (*FIRE, 1))
    off = np.abs(np.asarray(pen.image(), np.int32) - art).max()
    bad += off > 1
    print(f"{'ok ' if off <= 1 else 'BAD'} in-app rebuild differs from splash.png by at most {off}/255")
    print("lamp rect", lamp_rect())
    for r in word_rects():
        print("word quad", ascii(r))
    return bad


# ---- Painter stand-in -------------------------------------------------------------------------------


@lru_cache(maxsize=None)
def face(size, bold):
    return ImageFont.truetype(str(PKG / ("appfont-display-bold.ttf" if bold else "appfont-display.ttf")), size)


class Pen:
    """alpha / translate / rgb cascade over one frame, the way `Painter` folds them into each call."""

    def __init__(self, px=None, a=1.0, dx=0, dy=0, gain=1.0):
        self.px = np.zeros((H, W, 3)) if px is None else px
        self.a, self.dx, self.dy, self.gain = a, dx, dy, gain

    def alpha(self, m):
        return Pen(self.px, self.a * m, self.dx, self.dy, self.gain)

    def translate(self, dx, dy):
        return Pen(self.px, self.a, self.dx + round(dx), self.dy + round(dy), self.gain)

    def rgb(self, m):
        return Pen(self.px, self.a, self.dx, self.dy, self.gain * m)

    def image(self):
        return to_image(self.px)

    def _box(self, x, y, w, h):
        x0, y0 = max(0, math.floor(x)), max(0, math.floor(y))
        x1, y1 = min(W, math.ceil(x + w)), min(H, math.ceil(y + h))
        if x1 <= x0 or y1 <= y0 or self.a <= 0.002:
            return None
        ys, xs = np.mgrid[y0:y1, x0:x1].astype(np.float64)
        return (slice(y0, y1), slice(x0, x1)), xs + 0.5, ys + 0.5

    def _over(self, at, col, a):
        self.px[at] = self.px[at] * (1 - a[..., None]) + np.clip(col, 0, 1) * self.gain * a[..., None]

    def rect(self, x, y, w, h, r, top, bot=None):
        x, y, bot = x + self.dx, y + self.dy, bot or top
        box = self._box(x - 1, y - 1, w + 2, h + 2)
        if box:
            at, xs, ys = box
            v = np.clip((ys - y) / h, 0, 1)[..., None]
            col = np.array(top) * (1 - v) + np.array(bot) * v
            c = cover(sd_box(xs, ys, x, y, w, h, min(r, w / 2, h / 2)))
            self._over(at, col[..., :3], col[..., 3] * c * self.a)

    def rring(self, x, y, w, h, r, width, col):
        x, y = x + self.dx, y + self.dy
        box = self._box(x - 1, y - 1, w + 2, h + 2)
        if box:
            at, xs, ys = box
            d = sd_box(xs, ys, x, y, w, h, min(r, w / 2, h / 2))
            self._over(at, np.array(col[:3]), cover(d) * cover(-d - width) * col[3] * self.a)

    def tex(self, art, x, y, w, h, r=0, a=1.0, uv=(0, 0, 1, 1)):
        x, y = x + self.dx, y + self.dy
        box = self._box(x, y, w, h)
        if box:
            at, xs, ys = box
            th, tw = art.shape[:2]
            tx = ((uv[0] + (xs - x) / w * (uv[2] - uv[0])) * tw).astype(int).clip(0, tw - 1)
            ty = ((uv[1] + (ys - y) / h * (uv[3] - uv[1])) * th).astype(int).clip(0, th - 1)
            c = cover(sd_box(xs, ys, x, y, w, h, r)) if r else np.ones(xs.shape)
            tone = art[ty, tx]
            self._over(at, tone[..., :3], c * a * self.a * (tone[..., 3] if tone.shape[-1] == 4 else 1))

    def text(self, s, x, cy, size, col, align=0, bold=True):
        f = face(size, bold)
        w = f.getlength(s)
        x = round(x + self.dx - w * align / 2)
        _, top, _, bottom = f.getbbox("H", anchor="ls")
        base = round(cy + self.dy - (top + bottom) / 2)
        box = self._box(x - 4, base - size, w + 8, size * 1.4)
        if box:
            at = box[0]
            m = Image.new("L", (at[1].stop - at[1].start, at[0].stop - at[0].start))
            ImageDraw.Draw(m).text((x - at[1].start, base - at[0].start), s, font=f, fill=255, anchor="ls")
            self._over(at, np.array(col[:3]), np.asarray(m, np.float64) / 255 * (col[3] if len(col) > 3 else 1) * self.a)


def out_cubic(t):
    t = min(max(t, 0.0), 1.0)
    return 1 - (1 - t) ** 3


def in_out_cubic(t):
    t = min(max(t, 0.0), 1.0)
    return 4 * t**3 if t < 0.5 else 1 - (2 - 2 * t) ** 3 / 2


def span(now, start, dur, curve=out_cubic):
    return curve((now - start) / dur)


def lerp(a, b, t):
    return a + (b - a) * t


# ---- motion tokens (docs/BRAND-TRANSITIONS.md section 5) ----------------------------------------------

LEAVE, STEP, PAGE, FLIGHT, DEVELOP, DIM, LAUNCH = 90, 160, 200, 240, 300, 170, 360
FALLOFF_PX, FALLOFF_MAX = 16, 90
RISE = 28


def reach_ms(lamp, x, y):
    lx, ly, lw, lh = lamp
    return min(math.hypot(x - lx - lw / 2, y - ly - lh / 2) / FALLOFF_PX, FALLOFF_MAX)


def lamp(p, a, ra, b, rb, t, fill=0.0):
    """The one moving object: a rounded rect from `a` to `b`, ringed in Fire."""
    x, y, w, h = (lerp(i, j, t) for i, j in zip(a, b))
    r = lerp(ra, rb, t)
    if fill > 0:
        p.rect(x, y, w, h, r, (*FIRE, fill))
    p.rring(x, y, w, h, r, 4, (*FIRE, 1))


# ---- invented artwork ---------------------------------------------------------------------------------

TITLES = [
    ("Salt Road", "2024  ·  2h 11m  ·  Drama", "#0F2A33", "#2F7C86", "#F0C98A", 0),
    ("Night Ferry", "2023  ·  1h 48m  ·  Thriller", "#0E1430", "#30488C", "#DDE6F5", 1),
    ("The Orchard", "2025  ·  1h 56m  ·  Family", "#16240F", "#5D8A3A", "#F4D06A", 2),
    ("Glasshouse", "2022  ·  2h 02m  ·  Mystery", "#2A0F1F", "#9C3558", "#F3B6A6", 3),
    ("Low Tide", "2024  ·  1h 39m  ·  Drama", "#1C1A2E", "#6C5AA0", "#E9D3F2", 0),
    ("Copper Sun", "2021  ·  2h 20m  ·  Western", "#2B1408", "#A8501F", "#FFD9A0", 2),
    ("Signal Hill", "2025  ·  1h 52m  ·  Sci-Fi", "#071F1C", "#1F7A66", "#BFF0D8", 1),
    ("Paper Moon", "2020  ·  1h 44m  ·  Comedy", "#1A1B22", "#5B6072", "#F2EDE0", 3),
    ("Wintering", "2023  ·  2h 05m  ·  Drama", "#101E2C", "#4F7FA6", "#FFFFFF", 0),
    ("Red Letter", "2024  ·  1h 59m  ·  Crime", "#26080A", "#A6242B", "#F7C9B0", 1),
    ("Halfway", "2022  ·  1h 41m  ·  Romance", "#241318", "#B2617A", "#FFE1D2", 2),
    ("Long Field", "2025  ·  2h 14m  ·  Western", "#1F1B0B", "#8B7A2E", "#F6E7B0", 3),
    ("Undertow", "2021  ·  1h 50m  ·  Thriller", "#071822", "#17627F", "#A9E4F2", 1),
    ("Small Hours", "2024  ·  1h 33m  ·  Drama", "#150F26", "#51389B", "#F5B98C", 0),
]


@lru_cache(maxsize=None)
def art(i, w, h, titled=False, rest=False):
    """A flat printed picture for title `i`: a disc, three ridges and a figure, varied by `kind`."""
    name, _, dark, mid, light, kind = TITLES[i]
    dark, mid, light = (np.array(rgb(c)) for c in (dark, mid, light))
    x, y = pixels(w, h)
    u, v = (x - w / 2) / h, y / h
    px = dark + (mid - dark) * np.clip(v * 1.25, 0, 1)[..., None]
    cx, cy, r = [(0.12, 0.34, 0.15), (-0.18, 0.26, 0.10), (0.0, 0.42, 0.21), (0.22, 0.30, 0.12)][kind]
    c = cover((np.hypot(u - cx, v - cy) - r) * h)[..., None]
    px = px * (1 - c) + light * c
    for k in range(3):
        ridge = 0.58 + 0.12 * k + (0.05 - 0.01 * k) * np.sin(u * (5 + 2 * k + kind) + i * 1.7 + k * 2.1)
        c = cover((ridge - v) * h)[..., None]
        px = px * (1 - c) + (mid * (0.62 - 0.2 * k) + dark * 0.35) * c
    fx = [-0.1, 0.14, 0.05, -0.16][kind]
    body = np.minimum(sd_box(u, v, fx - 0.018, 0.60, 0.036, 0.16, 0.018), np.hypot(u - fx, v - 0.585) - 0.017)
    c = cover(body * h)[..., None]
    px = px * (1 - c) + dark * 0.35 * c
    if titled:
        im = to_image(px)
        f = face(round(h * 0.085), True)
        ImageDraw.Draw(im).text((w / 2, h * 0.92), name, font=f, fill=tuple(round(c * 255) for c in light), anchor="ms")
        px = np.asarray(im, np.float64) / 255
    if rest:
        px = px * 0.62 + 0.02
    return px


def poster(i, rest=False):
    return art(i, 240, 360, True, rest)


@lru_cache(maxsize=1)
def dissolve():
    """The hero's lower edge, as a plain ramp of the canvas colour."""
    v = np.linspace(0, 1, 118)[:, None]
    out = np.empty((118, 1, 4))
    out[..., :3] = (0.026, 0.016, 0.030)
    out[..., 3] = np.clip(v**1.5 * 1.15 - 0.05, 0, 1)
    return out


# ---- the app's screens, from app/src/lamplight.rs ------------------------------------------------------

CARD = (96, 672, 720, 324)
PLAY = (136, 930, 196, 64)
NAV = ["Home", "Movies", "Series", "Library", "Search", "Settings"]


def canvas(p, i):
    t = np.array(rgb(TITLES[i][3]))
    top = (0.050 + t[0] * 0.11, 0.028 + t[1] * 0.11, 0.052 + t[2] * 0.11, 1)
    p.rect(0, 0, W, H, 0, top, (0.020, 0.011, 0.024, 1))


def glass(p, x, y, w, h, r, i):
    t = rgb(TITLES[i][3])
    p.rect(x + 2, y + 10, w - 4, h, r, (0.01, 0.004, 0.012, 0.30), (0.01, 0.004, 0.012, 0.42))
    top = [a * 0.8 + b * 0.124 for a, b in zip((0.20, 0.12, 0.18), t)]
    bot = [a * 0.84 + b * 0.08 for a, b in zip((0.10, 0.06, 0.11), t)]
    p.rect(x, y, w, h, r, (*top, 0.62), (*bot, 0.74))
    p.rring(x, y, w, h, r, 1.4, (*RIM, 0.20))
    p.rect(x + 2, y + 2, w - 4, h * 0.55, r - 2, (*RIM, 0.085), (*RIM, 0.0))


def nav_pills():
    f = face(26, True)
    widths = [f.getlength(s) + 48 for s in NAV]
    x, out = 960 - (sum(widths) + 30) / 2, []
    for w in widths:
        out.append((x, 56, w, 40))
        x += w + 6
    return out


def top_bar(p, active, focused=None):
    p.rect(96, 36, 1728, 76, 38, (0.20, 0.12, 0.18, 0.56), (0.10, 0.06, 0.11, 0.68))
    p.rring(96, 36, 1728, 76, 38, 1.4, (*RIM, 0.22))
    for i, (label, pill) in enumerate(zip(NAV, nav_pills())):
        if i == focused:
            p.rect(*pill, 20, (*FIRE, 1))
        elif i == active:
            p.rect(*pill, 20, (*RIM, 0.15), (*RIM, 0.11))
        p.text(label, pill[0] + 24, 74, 26, INK if i == focused else CREAM if i == active else SAND)
    p.text("9:41", 1796, 74, 26, CREAM, 2)


def hero(p, i, h, a=1.0):
    p.tex(art(i, 960, 540), 0, 0, W, h, a=a, uv=(0, 0.04, 1, 0.04 + h / 1080))
    p.tex(dissolve(), 0, h - 100, W, 118, a=a)


def home(p, first, label, hint, light=lambda x, y: 1.0, ring=True, hero_a=1.0, bar_a=1.0, dy=0.0, row_a=1.0, slide=0.0, card_a=1.0, behind=None):
    canvas(p, first)
    hero(p, first if behind is None else behind, 624, hero_a)
    top_bar(p.alpha(bar_a), 0)
    q = p.translate(0, dy).alpha(row_a)
    k = q.alpha(light(456, 834))
    k.text(label, 96, 646, 32, CREAM)
    k = k.alpha(card_a)
    glass(k, *CARD, 28, first)
    k.tex(poster(first), 96, 672, 216, 324, 28)
    name, facts = TITLES[first][:2]
    k.text(name, 340, 712, 38, CREAM)
    k.text(facts, 340, 754, 24, SAND, bold=False)
    for n, line in enumerate(("Someone left the lamp on. A quiet story", "about who comes home to find it, and", "what they decide to say.")):
        k.text(line, 340, 792 + n * 30, 24, SAND, bold=False)
    k.text("Ends 11:52", 340, 956, 26, CREAM)
    if ring:
        p.rring(*CARD, 28, 4, (*FIRE, 1))
    for rank in range(5):
        x = 852 + rank * 252
        q.alpha(light(x + 108, 834)).translate(slide, 0).tex(poster((first + rank + 1) % len(TITLES), True), x, 672, 216, 324, 24)
    q.alpha(light(200, 1040)).text(hint, 96, 1040, 28, SAND, bold=False)


def grid_rect(slot):
    return (96 + slot % 7 * 252, 256 + slot // 7 * 394, 216, 324)


def grid(p, active, chosen, focused_bar=None, light=lambda x, y: 1.0, ring=True):
    canvas(p, chosen)
    top_bar(p, active, focused_bar)
    h = p.alpha(light(250, 190))
    h.text(NAV[active], 96, 168, 54, CREAM)
    h.text("Popular on Cinemeta  ·  50 titles", 96, 220, 26, SAND, bold=False)
    for slot in range(14):
        x, y, w, hh = grid_rect(slot)
        q = p.alpha(light(x + 108, y + 162))
        q.tex(poster(slot, slot != chosen), x, y, w, hh, 22)
        q.text(TITLES[slot][0], x, y + 350, 24, CREAM if slot == chosen else SAND)
        q.text(TITLES[slot][1][:4], x, y + 378, 21, DUST, bold=False)
        if slot == chosen and ring:
            p.rring(x, y, w, hh, 22, 4, (*FIRE, 1))


SOURCES = [("4K", "Dolby Vision", "Atmos", "24.1 GB"), ("4K", "HDR10", "Atmos", "18.6 GB"), ("4K", "HDR10", "5.1", "14.2 GB"), ("1080p", "SDR", "5.1", "8.7 GB"), ("1080p", "SDR", "Stereo", "3.9 GB")]


def detail(p, i, active, hero_a=1.0, sheet_a=1.0, dy=0.0, play=True):
    canvas(p, i)
    hero(p, i, 564, hero_a)
    top_bar(p, active)
    q = p.alpha(sheet_a).translate(0, dy)
    glass(q, 96, 540, 1728, 480, 32, i)
    q.text(TITLES[i][0], 136, 584, 56, CREAM)
    q.text(TITLES[i][1] + "  ·  IMDb 7.8", 136, 632, 25, SAND, bold=False)
    for n, line in enumerate(("Someone left the lamp on. A quiet story about who comes home to find it,", "and what they decide to say. Shot over one winter on the north coast.")):
        q.text(line, 136, 684 + n * 31, 25, SAND, bold=False)
    if play:
        q.rect(*PLAY, 32, (*FIRE, 1))
    else:
        q.rect(*PLAY, 32, (*RIM, 0.08))
    q.text("Play", 234, 962, 30, INK if play else CREAM, 1)
    q.text("4K  ·  Dolby Vision  ·  Atmos", 364, 948, 26, CREAM)
    q.text("best match for this TV", 364, 976, 22, SAND, bold=False)
    q.text("Sources", 1112, 584, 30, CREAM)
    for n, row in enumerate(SOURCES):
        y = 614 + n * 78
        q.rect(1112, y, 672, 68, 22, (*RIM, 0.085), (*RIM, 0.05))
        for text, x, al, b in zip(row, (1136, 1308, 1548, 1760), (0, 0, 0, 2), (True, False, False, True)):
            q.text(text, x, y + 34, 26, CREAM if b else SAND, al, b)


FIELD = (96, 140, 1728, 84)
RESULT = (96, 250, 720, 324)


def search(p, i, light, ring=True, typed=""):
    """Search as the TV shows it: the field, then webOS's own keyboard or the results."""
    canvas(p, i)
    top_bar(p, 4)
    k = p.alpha(light(960, 182))
    glass(k, *FIELD, 42, i)
    if typed:
        k.text(typed, 140, 182, 42, CREAM)
    else:
        k.text("Search movies and series", 140, 182, 40, (*SAND, 0.55), bold=False)
    if ring:
        p.rring(*FIELD, 42, 4, (*FIRE, 1))
    if not typed:
        p.alpha(light(960, 264)).text("Use the TV keyboard to type  ·  Back closes it", 96, 264, 28, SAND, bold=False)


def results(p, i, light=lambda x, y: 1.0, ring=True):
    search(p, i, light, ring=False, typed="the")
    k = p.alpha(light(456, 412))
    glass(k, *RESULT, 28, i)
    k.tex(poster(i), 96, 250, 216, 324, 28)
    k.text(TITLES[i][0], 340, 290, 38, CREAM)
    k.text(TITLES[i][1], 340, 332, 24, SAND, bold=False)
    if ring:
        p.rring(*RESULT, 28, 4, (*FIRE, 1))
    for rank in range(5):
        x = 852 + rank * 252
        p.alpha(light(x + 108, 412)).tex(poster((i + rank + 1) % len(TITLES), True), x, 250, 216, 324, 24)


def tv_keyboard(p, a):
    """Stand-in for webOS's keyboard, which the compositor draws over the app."""
    q = p.alpha(a)
    q.rect(0, 660, W, 420, 0, (0.16, 0.16, 0.17, 1))
    q.text("webOS keyboard", 960, 870, 30, (0.62, 0.62, 0.64), 1, False)


def film(p, i):
    p.tex(art(i, 1920, 1080), 0, 0, W, H)


def controls(p, i, a, dy):
    q = p.alpha(a)
    for y0, y1, a0, a1 in ((500, 640, 0, 0.24), (640, 744, 0.24, 0.60), (744, 880, 0.60, 0.78), (880, 1080, 0.78, 0.88)):
        q.rect(0, y0, W, y1 - y0, 0, (0, 0, 0, a0), (0, 0, 0, a1))
    q = q.translate(0, dy)
    q.text(TITLES[i][0], 96, 774, 56, CREAM)
    q.text("4K  ·  Dolby Vision  ·  Atmos", 96, 828, 28, SAND, bold=False)
    q.text("Ends 11:52", 1824, 828, 28, CREAM, 2)
    q.rect(96, 871, 1728, 14, 7, (*RIM, 0.22))
    q.rect(96, 871, 620, 14, 7, (*SAND, 1))
    glass(q, 776, 908, 368, 120, 60, i)
    q.rect(796, 928, 80, 80, 40, (*RIM, 0.10))
    q.rect(1044, 928, 80, 80, 40, (*RIM, 0.10))
    q.text("10", 836, 968, 26, CREAM, 1)
    q.text("30", 1084, 968, 26, CREAM, 1)
    q.rect(910, 918, 100, 100, 50, (*FIRE, 1))
    q.rect(943, 946, 12, 44, 4, (*INK, 1))
    q.rect(965, 946, 12, 44, 4, (*INK, 1))


def picker(p, i, a, dy):
    q = p.alpha(a).translate(0, dy)
    t = rgb(TITLES[i][3])
    q.rect(1124, 410, 700, 426, 30, tuple(0.13 + c * 0.2 for c in t) + (0.94,), tuple(0.06 + c * 0.1 for c in t) + (0.96,))
    q.rring(1124, 410, 700, 426, 30, 1.4, (*RIM, 0.2))
    q.text("Subtitles", 1154, 454, 26, SAND, bold=False)
    for n, row in enumerate(("Off", "English  ·  Current", "English SDH", "French", "Arabic")):
        if n == 1:
            q.rect(1142, 490 + n * 66, 664, 56, 18, (*FIRE, 1))
        q.text(row, 1162, 518 + n * 66, 28, INK if n == 1 else CREAM, bold=n == 1)


# ---- transitions ---------------------------------------------------------------------------------------


def draw_word(p, art_px, alpha_of):
    for char, x, y, w, h in word_rects():
        p.alpha(alpha_of(char)).tex(art_px, x, y, w, h, uv=(x / W, y / H, (x + w) / W, (y + h) / H))


def launch(now):
    p = Pen()
    if now >= 240:
        g = span(now, 240, DEVELOP)
        light = lambda x, y: span(now, 300 + reach_ms(CARD, x, y), PAGE)
        home(p.rgb(g), 0, "Popular movies", "Popular series  ·  Down", light, ring=now >= 480, bar_a=span(now, 300, PAGE))
    order = {"o": 0, "\u0131": 30, "v": 60, "u": 90, "n": 120}
    if now < 240:
        draw_word(p, splash_px(), lambda c: 1 - span(now, order[c], 110))
    if now < 480:
        t = span(now, 120, LAUNCH, in_out_cubic)
        fill = 1 - span(now, 120, 200)
        x, y, w, h = (lerp(a, b, t) for a, b in zip(lamp_rect(), CARD))
        r = lerp(LAMP[2] * UNIT, 28, t)
        p.rect(x, y, w, h, r, (*FIRE, fill))
        p.rring(x, y, w, h, r, 4, (*FIRE, 1))
    return p.image()


def home_to_detail(now):
    p = Pen()
    if now < 0:
        home(p, 0, "Popular movies", "Popular series  ·  Down")
        return p.image()
    e = span(now, 0, PAGE)
    detail(p, 0, 0, 1.0, e, RISE * (1 - e), play=now >= FLIGHT)
    p.alpha(1 - span(now, 0, 120)).tex(poster(0), 96, 672, 216, 324, 28)
    if now < FLIGHT:
        lamp(p, CARD, 28, PLAY, 32, span(now, 0, FLIGHT))
    return p.image()


def grid_to_detail(now):
    p, slot = Pen(), 9
    if now < 0:
        grid(p, 1, slot)
        return p.image()
    e = span(now, 0, PAGE)
    detail(p, slot, 1, span(now, 60, DEVELOP), e, RISE * (1 - e), play=now >= FLIGHT)
    p.alpha(1 - span(now, 0, 120)).tex(poster(slot), *grid_rect(slot), 22)
    if now < FLIGHT:
        lamp(p, grid_rect(slot), 22, PLAY, 32, span(now, 0, FLIGHT))
    return p.image()


def detail_to_grid(now):
    p, slot = Pen(), 9
    if now < 0:
        detail(p, slot, 1)
        return p.image()
    at = grid_rect(slot)
    light = lambda x, y: 1.0 if (x, y) == (at[0] + 108, at[1] + 162) else span(now, reach_ms(at, x, y), PAGE)
    grid(p, 1, slot, light=light, ring=now >= FLIGHT)
    if now < FLIGHT:
        lamp(p, PLAY, 32, at, 22, span(now, 0, FLIGHT), fill=1 - span(now, 0, LEAVE))
    return p.image()


def bar_to_search(now):
    p = Pen()
    if now < 0:
        grid(p, 1, 2, focused_bar=4, ring=False)
        return p.image()
    pill = nav_pills()[4]
    search(p, 2, lambda x, y: span(now, reach_ms(pill, x, y), PAGE), ring=now >= FLIGHT)
    if now < FLIGHT:
        lamp(p, pill, 20, FIELD, 42, span(now, 0, FLIGHT), fill=1 - span(now, 0, LEAVE))
    if now > 600:
        tv_keyboard(p, 1.0)
    return p.image()


def result_to_detail(now):
    p, i = Pen(), 4
    if now < 0:
        results(p, i)
        return p.image()
    e = span(now, 0, PAGE)
    detail(p, i, 4, span(now, 60, DEVELOP), e, RISE * (1 - e), play=now >= FLIGHT)
    p.alpha(1 - span(now, 0, 120)).tex(poster(i), 96, 250, 216, 324, 28)
    if now < FLIGHT:
        lamp(p, RESULT, 28, PLAY, 32, span(now, 0, FLIGHT))
    return p.image()


def row_down(now):
    p = Pen()
    if now < 0:
        home(p, 0, "Popular movies", "Popular series  ·  Down")
        return p.image()
    e = span(now, 0, STEP)
    behind = None if now > 800 else 0
    home(p, 7, "Popular series", "Popular movies  ·  Up", dy=RISE * (1 - e), row_a=e, behind=behind)
    return p.image()


def next_title(now):
    p = Pen()
    if now < 0:
        home(p, 0, "Popular movies", "Popular series  ·  Down")
        return p.image()
    slide = 252 * (1 - span(now, 0, STEP))
    behind = None if now > 800 else 0
    home(p, 1, "Popular movies", "Popular series  ·  Down", slide=slide, card_a=span(now, 0, 120), behind=behind)
    return p.image()


def playback(now):
    p, i = Pen(), 0
    if now < 0:
        detail(p, i, 0)
    elif now < DIM:
        detail(p.rgb(1 - span(now, 0, DIM)), i, 0)
    else:
        film(p, i)
        e = span(now, 400, 180)
        controls(p, i, e, 20 * (1 - e))
        if now > 900:
            e = span(now, 1000, STEP)
            picker(p, i, e, 16 * (1 - e))
    return p.image()


BOARD = [
    ("Launch", launch, [(0, "0 ms  system splash = first app frame"), (110, "110 ms  far letters go dark first"), (300, "300 ms  the lamp leaves for the card"), (760, "At rest  the lamp is the focus ring")]),
    ("Home to Detail", home_to_detail, [(-1, "OK pressed"), (50, "50 ms  backdrop stays, sheet rises"), (110, "110 ms  the ring heads for Play"), (400, "At rest")]),
    ("Poster to Detail", grid_to_detail, [(-1, "OK pressed"), (40, "40 ms  only the chosen poster stays lit"), (120, "120 ms  backdrop develops"), (500, "At rest")]),
    ("Back to the grid", detail_to_grid, [(-1, "Back pressed"), (35, "35 ms  your poster is already lit"), (90, "90 ms  light spreads outward from it"), (400, "At rest")]),
    ("Top bar to Search", bar_to_search, [(-1, "Search focused in the bar"), (35, "35 ms  the pill opens out"), (90, "90 ms"), (900, "At rest  the lamp rings the field")]),
    ("Search result to Detail", result_to_detail, [(-1, "OK pressed"), (40, "40 ms"), (120, "120 ms  backdrop develops"), (500, "At rest")]),
    ("Next row", row_down, [(-1, "Down pressed"), (25, "25 ms  ring holds still"), (70, "70 ms  new row settles under it"), (900, "At rest  the backdrop follows after a pause")]),
    ("Next title", next_title, [(-1, "Right pressed"), (20, "20 ms  strip slides one place"), (60, "60 ms  card text fades in"), (900, "At rest")]),
    ("Playback", playback, [(50, "50 ms  lights down"), (450, "Controls  50 ms in"), (900, "Controls at rest"), (1300, "Track picker")]),
]


def storyboard():
    fw, fh, gap, left, top, head = 608, 342, 24, 40, 130, 92
    wide = left * 2 + 4 * fw + 3 * gap
    im = Image.new("RGB", (wide, top + len(BOARD) * (fh + head)), "#0B0709")
    d = ImageDraw.Draw(im)
    tone = lambda c: tuple(round(v * 255) for v in c)
    d.text((left, 70), "Nuvio transitions: one lamp, and it goes where you go", font=face(40, True), fill=tone(CREAM), anchor="ls")
    for r, (name, run, frames) in enumerate(BOARD):
        y = top + r * (fh + head)
        d.text((left, y + 26), name, font=face(28, True), fill=tone(FIRE), anchor="ls")
        for c, (now, caption) in enumerate(frames):
            x = left + c * (fw + gap)
            im.paste(run(now).resize((fw, fh), Image.LANCZOS), (x, y + 38))
            if c:
                d.text((x, y + 26), caption, font=face(22, False), fill=tone(SAND), anchor="ls")
            else:
                w = face(28, True).getlength(name)
                d.text((x + w + 20, y + 26), caption, font=face(22, False), fill=tone(SAND), anchor="ls")
        print("storyboard:", name)
    im.save(HERE / "brand-transitions-storyboard.png", optimize=True)


def icon_sheet():
    im = Image.new("RGB", (1920, 1200), "#17131A")
    d = ImageDraw.Draw(im)
    tone = lambda c: tuple(round(v * 255) for v in c)
    note = lambda x, y, s, a="ls": d.text((x, y), s, font=face(24, False), fill=tone(SAND), anchor=a)
    im.paste(icon(720), (60, 60))
    note(60, 820, "Master, 80-unit grid")
    guide = Image.new("RGB", (720, 720), "black")
    guide.paste(icon(720))
    g = ImageDraw.Draw(guide)
    for k in range(0, 721, 45):
        g.line([(k, 0), (k, 720)], fill=(38, 30, 34))
        g.line([(0, k), (720, k)], fill=(38, 30, 34))
    mark = icon(720)
    guide.paste(mark, (0, 0), mark.convert("L").point(lambda v: 255 if v > 20 else 0))
    g.ellipse([36, 36, 684, 684], outline=tone(FIRE), width=2)
    g.rectangle([135, 153, 585, 567], outline=tone(DUST), width=2)
    for reach in REACH[:2]:
        r, cx, cy = reach * 9, 40 * 9, 53 * 9
        g.ellipse([cx - r, cy - r, cx + r, cy + r], outline=(150, 100, 60), width=1)
    im.paste(guide, (820, 60))
    note(820, 820, "Safe circle 90%, mark box, first two light steps")
    x = 60
    for name, size in ICONS.items():
        if size <= 160:
            im.paste(icon(size), (x, 880))
            note(x, 1080, f"{size}px")
            x += size + 50
    for shape in ("circle", "squircle", "rounded"):
        m = Image.new("L", (800, 800))
        md = ImageDraw.Draw(m)
        if shape == "circle":
            md.ellipse([0, 0, 799, 799], fill=255)
        elif shape == "rounded":
            md.rounded_rectangle([0, 0, 799, 799], 150, fill=255)
        else:
            px, py = pixels(800, 800)
            s = (np.abs(px / 400 - 1) ** 4.6 + np.abs(py / 400 - 1) ** 4.6) <= 1
            m = Image.fromarray((s * 255).astype(np.uint8), "L")
        im.paste(icon(200), (x + 40, 860), m.resize((200, 200), Image.LANCZOS))
        note(x + 140, 1100, shape, "ms")
        x += 240
    # A launcher row: neighbours are plain tiles, no real brands.
    for k in range(4):
        X = x + 80 + k * 130
        if k == 1:
            im.paste(icon(80), (X, 920))
        else:
            d.rectangle([X, 920, X + 79, 999], fill=("#8A1F2B", "", "#1F5FA8", "#E8E8EA")[k])
    note(x + 80, 1080, "80px beside loud tiles")
    im.save(HERE / "brand-icon-sheet.png", optimize=True)


def main():
    want = sys.argv[1:] or ["assets", "previews"]
    if "assets" in want:
        write_assets()
    if "previews" in want:
        to_image(splash_px()).save(HERE / "brand-splash.png", optimize=True)
        icon_sheet()
        storyboard()
    sys.exit(1 if check() else 0)


if __name__ == "__main__":
    main()
