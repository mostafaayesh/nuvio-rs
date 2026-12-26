"""Renders docs/mockups/detail-*.png, the mockups for docs/DETAIL-REDESIGN.md.

    python docs/mockups/make_detail_mockups.py            # every mockup, then the contrast report
    python docs/mockups/make_detail_mockups.py series     # only names containing "series"

Needs Pillow, numpy and curl. Backdrops, logos, posters and stills come from metahub.space once and are
kept in <temp>/nuvio-detail-art (or $NUVIO_ART); anything that cannot be fetched is drawn as the app's
own missing-art state, so the script also works offline. No artwork is stored in the repository.

Titles, episode names, dates and synopses are Cinemeta's. Sources, sizes, progress and times are
illustrative. `Sheet` adds textures and grad4 to the Painter stand-in in make_controls_mockups.py;
every shape here is one the real Painter already has, and nothing is blurred.
"""

import os
import subprocess
import sys
import tempfile
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_controls_mockups as kit  # noqa: E402
from make_controls_mockups import CREAM, FIRE, H, INK, RIM, SAND, STAR, W, rgba, text_w  # noqa: E402

HERE = Path(__file__).resolve().parent
ART = Path(os.environ.get("NUVIO_ART") or Path(tempfile.gettempdir()) / "nuvio-detail-art")

# ---- geometry (docs/DETAIL-REDESIGN.md section 3) ---------------------------------------------------

HERO_H = 560
SHEET = (96, 524, 1728, 508, 32)
L, R = 136, 1784
LOGO_W, LOGO_H, LOGO_BOTTOM = 420, 150, 438
NAME_W = 720
FACTS_Y = 478
TABS_Y, TAB_H = 572, 56
TILE_W, TILE_H, TILE_STEP, TILE_Y = 312, 176, 334, 622
LIST_X, LIST_W, ROW_Y, ROW_H, ROW_STEP = 1104, 680, 604, 74, 83
PLAY_Y, PLAY_H = 940, 68
CHIP_X, CHIP_W = 1264, 520
GROUND = (0.075, 0.042, 0.082)


# ---- artwork ----------------------------------------------------------------------------------------


@lru_cache(maxsize=None)
def art(url, name):
    path = ART / name
    if not path.exists():
        ART.mkdir(parents=True, exist_ok=True)
        subprocess.run(["curl", "-sfL", "-m", "40", "-o", str(path), url], check=False)
    try:
        im = Image.open(path)
        im.load()
        return im
    except (OSError, ValueError):
        path.unlink(missing_ok=True)
        return None


def cover(im, w, h):
    k = max(w / im.width, h / im.height)
    im = im.convert("RGB").resize((max(w, round(im.width * k)), max(h, round(im.height * k))), Image.BILINEAR)
    x, y = (im.width - w) // 2, (im.height - h) // 2
    return im.crop((x, y, x + w, y + h))


def as_float(im):
    return np.asarray(im, np.float32) / 255


@lru_cache(maxsize=None)
def backdrop(tid):
    """lamplight::build_sky, then the aspect-true crop: 560 rows of the 1080, starting 4% down."""
    im = art(f"https://images.metahub.space/background/large/{tid}/img", f"{tid}-bg")
    if im is None:
        return None
    px = as_float(cover(im, 960, 540)) * (0.78, 0.74, 0.80) + np.array((3, 2, 8)) / 255
    full = np.repeat(np.repeat(px, 2, 0), 2, 1)
    return np.clip(full[43 : 43 + HERO_H], 0, 1).astype(np.float32)


@lru_cache(maxsize=None)
def tint_of(tid):
    im = art(f"https://images.metahub.space/poster/medium/{tid}/img", f"{tid}-poster")
    if im is None:
        return FIRE
    px = as_float(im.convert("RGB"))
    hi, lo = px.max(2), px.min(2)
    if not ((hi >= 0.15) & (hi - lo >= 0.18 * hi)).reshape(-1)[::16].any():
        return FIRE  # a grey poster has no colour to lend
    return kit.extract_accent(px)


@lru_cache(maxsize=None)
def logo(tid):
    """Trim to the ink, fit the box, and light up a logo too dark to read on the picture."""
    im = art(f"https://images.metahub.space/logo/medium/{tid}/img", f"{tid}-logo")
    if im is None or im.mode != "RGBA":
        return None
    box = im.getchannel("A").point(lambda a: 255 if a > 24 else 0).getbbox()
    if not box or box[2] - box[0] < 40 or box[3] - box[1] < 12:
        return None
    im = im.crop(box)
    k = min(LOGO_W / im.width, LOGO_H / im.height, 1.0)
    # Premultiply before scaling, so transparent pixels never leave a fringe.
    px = np.asarray(im, np.float32) / 255
    px[..., :3] *= px[..., 3:]
    size = (max(1, round(im.width * k)), max(1, round(im.height * k)))
    px = np.stack([np.asarray(Image.fromarray(px[..., c]).resize(size, Image.LANCZOS)) for c in range(4)], -1)
    px = np.clip(px, 0, 1)
    ink = px[px[..., 3] > 0.5]
    if len(ink) and np.percentile(kit.luminance(ink[:, :3]), 80) < 0.12:
        px[..., :3] = px[..., 3:] * np.array(CREAM, np.float32)
    return px


@lru_cache(maxsize=None)
def still(tid, season, episode):
    im = art(f"https://episodes.metahub.space/{tid}/{season}/{episode}/w780.jpg", f"{tid}-{season}-{episode}")
    return None if im is None else as_float(cover(im, TILE_W, TILE_H))


# ---- Painter stand-in -------------------------------------------------------------------------------


@lru_cache(maxsize=None)
def icon_mask(name, px):
    if name not in ("check", "chevron", "restart"):
        return kit.icon_mask(name, px)
    k = px * 8 / 24
    im = Image.new("L", (px * 8, px * 8), 0)
    d = ImageDraw.Draw(im)

    def stroke(pts, w):
        d.line([(x * k, y * k) for x, y in pts], fill=255, width=round(w * k), joint="curve")
        for x, y in (pts[0], pts[-1]):
            d.ellipse([(x - w / 2) * k, (y - w / 2) * k, (x + w / 2) * k, (y + w / 2) * k], fill=255)

    if name == "check":
        stroke([(5, 12.6), (10, 17.4), (19, 7)], 3.0)
    elif name == "chevron":
        stroke([(9, 5), (16, 12), (9, 19)], 2.8)
    else:
        a = np.radians(np.linspace(-60, 230, 60))
        stroke([(12 + 7.6 * np.cos(t), 12.6 + 7.6 * np.sin(t)) for t in a], 2.4)
        d.polygon([(x * k, y * k) for x, y in ((3.0, 2.8), (3.6, 10.6), (11.2, 7.4))], fill=255)
    return np.asarray(im.resize((px, px), Image.LANCZOS))


class Sheet(kit.Layer):
    def icon(self, name, cx, cy, px, col):
        self.mask(icon_mask(name, int(px)), cx - px / 2, cy - px / 2, col)

    def tex(self, img, x, y, rad=0.0, tint=(1, 1, 1), alpha=1.0):
        """Painter::tex at 1:1. RGB images are opaque; RGBA ones are premultiplied."""
        h, w = img.shape[:2]
        at, xs, ys = self._box(x, y, x + w, y + h)
        cover = np.full((h, w), alpha, np.float32)
        if rad:
            cover *= np.clip(0.5 - self._sd(xs, ys, x, y, w, h, rad)[0], 0, 1)
        a = cover * (img[..., 3] if img.shape[2] == 4 else 1.0)
        self._over(at, img[..., :3] * np.array(tint, np.float32) * cover[..., None], a)

    def grad4(self, x, y, w, h, tl, tr, bl, br):
        at, xs, ys = self._box(x, y, x + w, y + h)
        u, v = ((xs - x) / w)[..., None], ((ys - y) / h)[..., None]
        c = [np.array(k, np.float32) for k in (tl, tr, bl, br)]
        col = (c[0] * (1 - u) + c[1] * u) * (1 - v) + (c[2] * (1 - u) + c[3] * u) * v
        self._over(at, col[..., :3] * col[..., 3:], col[..., 3])


def fit(s, size, bold, width):
    if text_w(s, size, bold) <= width:
        return s
    while len(s) > 1 and text_w(s + "…", size, bold) > width:
        s = s[:-1]
    return s.rstrip(" ,.;:") + "…"


def wrap(s, size, width, lines, bold=False):
    out, line, words = [], "", s.split()
    for i, word in enumerate(words):
        trial = f"{line} {word}".strip()
        if text_w(trial, size, bold) <= width:
            line = trial
            continue
        if len(out) == lines - 1:
            return [*out, fit(" ".join([line, *words[i:]]), size, bold, width)]
        out.append(line)
        line = word
    return [*out, line] if line else out


# ---- shell ------------------------------------------------------------------------------------------


def glass(p, x, y, w, h, rad, tint, tinted=True):
    """lamplight::glass_impl, lifted."""
    p.rect(x + 2, y + 10, w - 4, h, rad, (0.01, 0.004, 0.012, 0.30), (0.01, 0.004, 0.012, 0.42))
    top, bot = (0.22, 0.14, 0.19), (0.11, 0.065, 0.12)
    if tinted:
        top = tuple(c * 0.80 + t * 0.124 for c, t in zip(top, tint))
        bot = tuple(c * 0.84 + t * 0.08 for c, t in zip(bot, tint))
    p.rect(x, y, w, h, rad, rgba(top, 0.62 if not tinted else 0.80), rgba(bot, 0.74 if not tinted else 0.88), rim=rgba(RIM, 0.12), rim_top=0.34, rim_w=1.4)
    p.rect(x + 2, y + 2, w - 4, h * 0.55, rad - 2, rgba(RIM, 0.085), rgba(RIM, 0.0))


@lru_cache(maxsize=None)
def dissolve():
    y, x = np.mgrid[0:100, 0:480]
    n = np.modf(52.982914 * np.modf(0.06711056 * (x & 63) + 0.00583715 * (y & 63))[0])[0]
    t = y / 99
    a = np.clip(t**1.5 * 1.15 - 0.05 + (n - 0.5) * 0.42, 0, 1).astype(np.float32)
    a = np.asarray(Image.fromarray(a).resize((W, 120), Image.NEAREST))
    return np.dstack([np.broadcast_to(a[..., None] * np.array(GROUND, np.float32), (120, W, 3)), a])


def shell(p, title, active):
    tint = tint_of(title["id"])
    p.rect(0, 0, W, H, 0, tuple(b + t * 0.11 for b, t in zip((0.050, 0.028, 0.052), tint)) + (1.0,), (0.020, 0.011, 0.024, 1.0))
    sky = None if title.get("no_art") else backdrop(title["id"])
    if sky is not None:
        p.tex(sky, 0, 0)
        p.tex(dissolve(), 0, HERO_H - 118)
        # The corner the title stands in: one grad4, dark only at the lower left.
        p.grad4(0, 170, 1180, HERO_H - 170, rgba(GROUND, 0), rgba(GROUND, 0), rgba(GROUND, 0.96), rgba(GROUND, 0))
        # Carry the dissolve's ground colour into the canvas, so the picture has no lower edge.
        p.rect(0, HERO_H, W, 300, 0, rgba(GROUND), rgba(GROUND, 0))
    glass(p, 96, 36, 1728, 76, 38, tint, tinted=False)
    words = ("Home", "Movies", "Series", "Library", "Search", "Settings")
    x = 960 - (sum(text_w(s, 26) + 48 for s in words) + 30) / 2
    for i, s in enumerate(words):
        w = text_w(s, 26) + 48
        if i == active:
            p.rect(x, 56, w, 40, 20, rgba(RIM, 0.15), rgba(RIM, 0.11))
        p.text(s, x + 24, 75, 26, rgba(CREAM if i == active else SAND))
        x += w + 6
    p.text("9:07", 1796, 75, 26, rgba(CREAM), True, 2)

    mark = None if title.get("no_logo") else logo(title["id"])
    if mark is not None:
        p.tex(mark, L, LOGO_BOTTOM - mark.shape[0])
    else:
        name = title["name"]
        size = next((s for s in range(68, 46, -2) if text_w(name, s) <= NAME_W), None)
        rows = [name] if size else wrap(name, 48, NAME_W, 3, True)
        for i, row in enumerate(rows):
            p.text(row, L, LOGO_BOTTOM - 26 - (len(rows) - 1 - i) * 56, size or 48, rgba(CREAM))
    x = L
    if title.get("rating"):
        p.icon("star", x + 13, FACTS_Y - 1, 28, rgba(STAR))
        x += 36 + p.text(title["rating"], x + 36, FACTS_Y, 28, rgba(CREAM)) + 28
    p.text(title["facts"], x, FACTS_Y, 28, rgba(SAND), False)
    glass(p, *SHEET, tint)
    return tint


def star_mask(px):
    im = Image.new("L", (px * 8, px * 8), 0)
    a = np.radians(np.arange(10) * 36 - 90)
    r = np.where(np.arange(10) % 2, 4.6, 10.6)
    ImageDraw.Draw(im).polygon([((12 + q * np.cos(t)) * px / 3, (12.6 + q * np.sin(t)) * px / 3) for q, t in zip(r, a)], fill=255)
    return np.asarray(im.resize((px, px), Image.LANCZOS))


_base_icon = icon_mask


@lru_cache(maxsize=None)
def icon_mask(name, px):  # noqa: F811
    return star_mask(px) if name == "star" else _base_icon(name, px)


# ---- controls ---------------------------------------------------------------------------------------


def fire(p, x, y, w, h, rad):
    p.shadow_outside(x, y, w, h, rad, 30, 6, rgba(FIRE, 0.30))
    p.rect(x, y, w, h, rad, rgba(FIRE))


def pane(p, x, y, w, h, rad, chosen=False, wash=0.085):
    p.rect(x, y, w, h, rad, rgba(RIM, wash), rgba(RIM, wash * 0.6))
    p.ring(x, y, w, h, rad, 3.0 if chosen else 1.4, rgba(CREAM, 1.0 if chosen else 0.13))


def ring(p, x, y, w, h, rad, col):
    """Around pictures: 5 px dark gap, then 5 px of light."""
    p.ring(x - 5, y - 5, w + 10, h + 10, rad + 5, 5, rgba((0.05, 0.03, 0.055), 0.92))
    p.ring(x - 10, y - 10, w + 20, h + 20, rad + 10, 5, rgba(col))


def tick(p, cx, cy, d=34, lit=True):
    p.disc(cx, cy, d, rgba(CREAM if lit else SAND))
    p.icon("check", cx, cy, round(d * 0.72), rgba(INK))


def play_line(p, focus, label="Play", icon="play", resume=False, line1="", line2="", warn=False, width=640):
    w = max(200, 30 + 34 + 12 + text_w(label, 30) + 36)
    if focus == "play":
        fire(p, L, PLAY_Y, w, PLAY_H, 34)
    else:
        pane(p, L, PLAY_Y, w, PLAY_H, 34, wash=0.15)
    col = rgba(INK if focus == "play" else CREAM)
    x0 = L + (w - 46 - text_w(label, 30)) / 2
    p.icon(icon, x0 + 17, PLAY_Y + 34, 34, col)
    p.text(label, x0 + 46, PLAY_Y + 34, 30, col)
    x = L + w + 16
    if resume:
        if focus == "restart":
            fire(p, x, PLAY_Y, 68, 68, 34)
        else:
            pane(p, x, PLAY_Y, 68, 68, 34, wash=0.10)
        p.icon("restart", x + 34, PLAY_Y + 34, 36, rgba(INK if focus == "restart" else CREAM))
        x += 84
    x += 16
    if warn:
        p.icon("alert", x + 15, PLAY_Y + 20, 30, rgba(STAR))
        p.text(fit(line1, 28, True, width - 42), x + 42, PLAY_Y + 20, 28, rgba(CREAM))
    else:
        p.text(fit(line1, 28, True, width), x, PLAY_Y + (20 if line2 else 34), 28, rgba(CREAM))
    if line2:
        p.text(fit(line2, 26, False, width), x, PLAY_Y + 53, 26, rgba(SAND), False)


def source_row(p, y, src, best=False, chosen=False, focused=False, x=LIST_X, w=LIST_W):
    picture, detail, size = src
    if focused:
        fire(p, x, y, w, ROW_H, 22)
        p.icon("play", x + 35, y + 37, 30, rgba(INK))
    else:
        pane(p, x, y, w, ROW_H, 22, chosen)
        if chosen:
            tick(p, x + 34, y + 37)
    main, rest = (INK, INK) if focused else (CREAM, SAND)
    right, used = x + w - 24, 0
    if size:
        used = p.text(size, right, y + (24 if best else 37), 28, rgba(main), True, 2) + 20
    if best:
        used = max(used, p.text("Best match", right, y + (53 if size else 37), 24, rgba(main), True, 2) + 20)
    room = right - used - x - 68
    if detail:
        p.text(fit(picture, 28, True, room), x + 68, y + 24, 28, rgba(main))
        p.text(fit(detail, 24, False, room), x + 68, y + 53, 24, rgba(rest), False)
    else:
        p.text(fit(picture, 28, True, room), x + 68, y + 37, 28, rgba(main))


def source_list(p, sources, chosen=0, focus=None, start=0):
    p.text("Sources", LIST_X, 570, 32, rgba(CREAM))
    count = f"{focus + 1} of {len(sources)}" if focus is not None else f"{len(sources)} found"
    p.text(count, R, 571, 26, rgba(SAND), False, 2)
    for slot in range(5):
        i = start + slot
        if i < len(sources):
            source_row(p, ROW_Y + slot * ROW_STEP, sources[i], i == 0, i == chosen, i == focus)
    if len(sources) > 5:
        span = 4 * ROW_STEP + ROW_H
        p.rect(1800, ROW_Y, 6, span, 3, rgba(CREAM, 0.12))
        p.rect(1800, ROW_Y + span * start / len(sources), 6, span * 5 / len(sources), 3, rgba(CREAM, 0.55))


def source_message(p, title, detail, icon=None, ghosts=False):
    p.text("Sources", LIST_X, 570, 32, rgba(CREAM))
    for slot in range(5 if ghosts else 0):
        a = 0.07 - slot * 0.012
        p.rect(LIST_X, ROW_Y + slot * ROW_STEP, LIST_W, ROW_H, 22, rgba(RIM, a), rgba(RIM, a * 0.6))
    if ghosts:
        p.text(title, LIST_X + 28, ROW_Y + 37, 28, rgba(CREAM))
        return
    pane(p, LIST_X, ROW_Y, LIST_W, 5 * ROW_STEP - 8, 22, wash=0.05)
    x = LIST_X + 40
    if icon:
        p.icon(icon, x + 20, 746, 40, rgba(STAR))
        x += 60
    p.text(title, x, 748, 32, rgba(CREAM))
    for i, row in enumerate(wrap(detail, 28, LIST_W - 80 - (60 if icon else 0), 2)):
        p.text(row, x, 802 + i * 38, 28, rgba(SAND), False)


def season_tabs(p, labels, active, focused=False, right_text=""):
    widths = [max(64, text_w(s, 28) + 40) for s in labels]
    x = L + p.text("Season", L, TABS_Y, 28, rgba(SAND), False) + 20
    room = 1420 - x
    lo = hi = active
    used = widths[active]
    while True:
        grew = False
        for i in (hi + 1, lo - 1):
            if 0 <= i < len(labels) and (i == hi + 1 or i == lo - 1) and used + widths[i] + 8 <= room - 96:
                used += widths[i] + 8
                lo, hi, grew = min(lo, i), max(hi, i), True
        if not grew:
            break
    if lo > 0:
        p.mask(icon_mask("chevron", 28)[:, ::-1], x, TABS_Y - 14, rgba(SAND))
        x += 40
    for i in range(lo, hi + 1):
        w = widths[i]
        if i == active and focused:
            fire(p, x, TABS_Y - TAB_H / 2, w, TAB_H, 28)
        elif i == active:
            p.rect(x, TABS_Y - TAB_H / 2, w, TAB_H, 28, rgba(RIM, 0.22), rgba(RIM, 0.16))
        p.text(labels[i], x + w / 2, TABS_Y, 28, rgba(INK if i == active and focused else CREAM if i == active else SAND), i == active or focused, 1)
        x += w + 8
    if hi < len(labels) - 1:
        p.icon("chevron", x + 18, TABS_Y, 28, rgba(SAND))
    p.text(right_text, R, TABS_Y, 26, rgba(SAND), False, 2)


def tile(p, x, y, number, name, picture, state="rest", watched=False, progress=0.0, airs=None, plain=False):
    """state: rest, chosen or focus. plain: full colour, no ring and no caption."""
    grade = (1, 1, 1) if plain or state != "rest" else (0.56, 0.60, 0.66) if watched else (0.74, 0.78, 0.84)
    if state == "focus":
        p.shadow_outside(x, y, TILE_W, TILE_H, 18, 34, 6, rgba(FIRE, 0.30))
    if picture is not None and not airs:
        p.tex(picture, x, y, 18, grade)
    else:
        p.rect(x, y, TILE_W, TILE_H, 18, rgba(RIM, 0.10), rgba(RIM, 0.05))
        p.text(str(number), x + TILE_W / 2, y + 66, 64, rgba(CREAM, 0.34), True, 1)
    p.rect(x, y + TILE_H * 0.36, TILE_W, TILE_H * 0.64, 18, rgba((0.02, 0.012, 0.024), 0.0), rgba((0.02, 0.012, 0.024), 0.96))
    if state != "rest":
        ring(p, x, y, TILE_W, TILE_H, 18, FIRE if state == "focus" else CREAM)
    if not plain:
        nx = x + 18
        nx += p.text(str(number), nx, y + TILE_H - 34, 26, rgba(CREAM)) + 12
        p.text(fit(name, 24, False, x + TILE_W - 16 - nx), nx, y + TILE_H - 34, 24, rgba(CREAM), False)
    if airs:
        aw = text_w(airs, 24) + 28
        p.rect(x + 12, y + 12, aw, 38, 19, rgba((0.05, 0.03, 0.055), 0.82))
        p.text(airs, x + 12 + aw / 2, y + 31, 24, rgba(CREAM), True, 1)
    if watched:
        tick(p, x + TILE_W - 30, y + 30)
    elif progress:
        p.rect(x + 18, y + TILE_H - 14, TILE_W - 36, 6, 3, rgba(CREAM, 0.30))
        p.rect(x + 18, y + TILE_H - 14, (TILE_W - 36) * progress, 6, 3, rgba(CREAM))


def rail(p, title, season, start, selected, focused):
    for slot in range(5):
        i = start + slot
        eps = title["seasons"][season]
        if i >= len(eps):
            break
        n, name = i + 1, eps[i]
        done = title.get("watched", {}).get(season, 0)
        part = title.get("partial", {}).get((season, n), 0.0)
        state = ("focus" if focused else "chosen") if n == selected else "rest"
        tile(p, L + slot * TILE_STEP, TILE_Y, n, name, still(title["id"], season, n), state, n <= done, part)


def about(p, heading, facts, words):
    """The two or three lines under the rail: whatever the lamp is on."""
    w = p.text(fit(heading, 32, True, 1100), L, 832, 32, rgba(CREAM))
    p.text(facts, L + w + 24, 833, 26, rgba(SAND), False)
    for i, row in enumerate(wrap(words, 26, R - L, 2)):
        p.text(row, L, 869 + i * 34, 26, rgba(SAND), False)


def source_chip(p, focused, picture, detail, count):
    if focused:
        fire(p, CHIP_X, PLAY_Y, CHIP_W, PLAY_H, 34)
    else:
        pane(p, CHIP_X, PLAY_Y, CHIP_W, PLAY_H, 34)
    main, rest = (INK, INK) if focused else (CREAM, SAND)
    p.icon("chevron", R - 34, PLAY_Y + 34, 28, rgba(main))
    w = p.text(count, R - 60, PLAY_Y + 34, 26, rgba(main), True, 2)
    room = R - 60 - w - 20 - CHIP_X - 34
    p.text(fit(picture, 26, True, room), CHIP_X + 34, PLAY_Y + 21, 26, rgba(main))
    p.text(fit(detail, 24, False, room), CHIP_X + 34, PLAY_Y + 51, 24, rgba(rest), False)


# ---- titles -----------------------------------------------------------------------------------------

DUNE = {
    "id": "tt15239678", "name": "Dune: Part Two", "rating": "8.4",
    "facts": "2024  ·  2h 47m",
    "about": "Paul Atreides unites with the Fremen while on a warpath of revenge against the conspirators who "
    "destroyed his family. Facing a choice between the love of his life and the fate of the universe, he "
    "endeavors to prevent a terrible future.",
    "credits": [("Genre", "Action, Adventure, Drama"), ("Director", "Denis Villeneuve"), ("Cast", "Timothée Chalamet, Zendaya, Rebecca Ferguson")],
    "sources": [
        ("4K  Dolby Vision", "Dolby Atmos  ·  Blu-ray remux", "84.2 GB"),
        ("4K  Dolby Vision", "Dolby Atmos  ·  Web", "27.6 GB"),
        ("4K  HDR10+", "TrueHD 7.1  ·  Blu-ray", "31.9 GB"),
        ("4K  HDR10", "DTS-HD 7.1  ·  Blu-ray", "24.3 GB"),
        ("4K", "Dolby Digital Plus 5.1  ·  Web", "18.8 GB"),
        ("1080p", "Dolby Atmos  ·  Blu-ray remux", "38.1 GB"),
        ("1080p", "DTS 5.1  ·  Blu-ray", "14.7 GB"),
        ("1080p", "Dolby Digital Plus 5.1  ·  Web", "9.4 GB"),
        ("1080p", "AAC  ·  Web", ""),
        ("720p", "AAC  ·  Web", "2.1 GB"),
    ],
}
BAD = {
    "id": "tt0903747", "name": "Breaking Bad", "rating": "9.5",
    "facts": "2008–2013  ·  5 seasons",
    "about": "A chemistry teacher diagnosed with inoperable lung cancer turns to manufacturing and selling "
    "methamphetamine with a former student to secure his family's future.",
    "tabs": ["1", "2", "3", "4", "5", "Specials"],
    "seasons": {
        3: ["No Mas", "Caballo Sin Nombre", "I.F.T.", "Green Light", "Mas", "Sunset", "One Minute", "I See You",
            "Kafkaesque", "Fly", "Abiquiu", "Half Measures", "Full Measure"],
        4: ["Box Cutter", "Thirty-Eight Snub", "Open House", "Bullet Points", "Shotgun", "Cornered", "Problem Dog",
            "Hermanos", "Bug", "Salud", "Crawl Space", "End Times", "Face Off"],
    },
    "watched": {3: 6}, "partial": {(3, 7): 0.52},
    "one_minute": "Hank's increasing volatility forces a confrontation with Jesse and trouble at work. Skyler "
    "pressures Walt to make a deal. Gus' actions have severe consequences.",
    "sources": [
        ("4K  HDR10", "DTS-HD 5.1  ·  Web", "11.8 GB"),
        ("4K", "Dolby Digital Plus 5.1  ·  Web", "8.6 GB"),
        ("1080p", "DTS-HD 5.1  ·  Blu-ray remux", "10.2 GB"),
        ("1080p", "DTS 5.1  ·  Blu-ray", "4.4 GB"),
        ("1080p", "Dolby Digital Plus 5.1  ·  Web", "2.9 GB"),
        ("720p", "AAC  ·  Web", "1.1 GB"),
        ("480p", "AAC  ·  Web", "390 MB"),
    ],
}
SIMPSONS = {
    "id": "tt0096697", "name": "The Simpsons", "rating": "8.6", "facts": "Since 1989  ·  38 seasons",
    "tabs": [str(n) for n in range(1, 39)] + ["Specials"],
    "seasons": {31: [
        "The Winter of Our Monetized Content", "Go Big or Go Homer", "The Fat Blue Line", "Treehouse of Horror XXX",
        "Gorillas on the Mast", "Marge the Lumberjill", "Livin' La Pura Vida", "Thanksgiving of Horror",
        "Todd, Todd, Why Hast Thou Forsaken Me?", "Bobby: It's Cold Outside", "Hail to the Teeth",
        "The Miseducation of Lisa Simpson", "Frinkcoin", "Bart the Bad Guy", "Screenless", "Better Off Ned",
        "Highway to Well", "The Incredible Lightness of Being a Baby", "Warrin' Priests (1)", "Warrin' Priests (2)",
        "The Hateful Eight-Year-Olds", "The Way of the Dog"]},
    "watched": {31: 10},
    "teeth": "Homer and Marge attend Artie Ziff's wedding and become quite uncomfortable when they realize that his "
    "bride-to-be is a clone of Marge. Meanwhile, Lisa grapples with the misogynistic implications of the immediate "
    "popularity she receives after getting her new Invisalign braces.",
}
STRANGELOVE = {
    "id": "tt0057012", "no_art": True, "no_logo": True, "rating": "8.3",
    "name": "Dr. Strangelove or: How I Learned to Stop Worrying and Love the Bomb",
    "facts": "1964  ·  1h 35m",
    "about": "After a rogue U.S. general orders an unauthorized nuclear attack on the Soviet Union, leaders in the "
    "War Room race to prevent global catastrophe.",
    "credits": [("Genre", "Comedy, War"), ("Director", "Stanley Kubrick"), ("Cast", "Peter Sellers, George C. Scott, Sterling Hayden")],
    "sources": [
        ("4K  HDR10", "DTS-HD  ·  Blu-ray remux", ""),
        ("1080p", "Blu-ray", "11.3 GB"),
        ("1080p", "", ""),
        ("Unlabelled source", "Dr Strangelove 1964 Criterion Collection Restored", "6.8 GB"),
    ],
}


def story(p, t):
    rows = wrap(t["about"], 30, 900, 5)
    for i, row in enumerate(rows):
        p.text(row, L, 572 + i * 42, 30, rgba(CREAM, 0.94), False)
    y = 572 + len(rows) * 42 + 26
    for label, names in t["credits"]:
        p.text(label, L, y, 26, rgba(SAND), False)
        p.text(fit(names, 26, True, 770), L + 130, y, 26, rgba(CREAM))
        y += 40


# ---- screens ----------------------------------------------------------------------------------------


def movie(p):
    shell(p, DUNE, 0)
    story(p, DUNE)
    source_list(p, DUNE["sources"])
    play_line(p, "play", line1="Best match, 4K Dolby Vision", line2="Ends 11:54")


def movie_source(p):
    shell(p, DUNE, 0)
    story(p, DUNE)
    source_list(p, DUNE["sources"], 0, 2)
    play_line(p, None, line1="Best match, 4K Dolby Vision", line2="Ends 11:54")


def movie_picked(p):
    shell(p, DUNE, 0)
    story(p, DUNE)
    source_list(p, DUNE["sources"], 3)
    play_line(p, "play", "Resume", resume=True, line1="Your pick, 4K HDR10", line2="1h 12m left  ·  Ends 10:19", width=520)


def bad_stage(p, zone):
    shell(p, BAD, 2)
    season_tabs(p, BAD["tabs"], 2, zone == "season", "Episode 7 of 13")
    rail(p, BAD, 3, 4, 7, zone == "rail")
    about(p, "One Minute", "May 3, 2010  ·  49m", BAD["one_minute"])
    play_line(p, zone, "Resume", resume=True, line1="S3 E7  ·  24m left", line2="Ends 9:31")
    source_chip(p, zone == "chip", "4K  HDR10", "Best match", "7 sources")


def series(p):
    bad_stage(p, "rail")


def series_play(p):
    bad_stage(p, "play")


def series_seasons(p):
    shell(p, BAD, 2)
    season_tabs(p, BAD["tabs"], 3, True, "13 episodes  ·  2011")
    rail(p, BAD, 4, 0, 0, False)
    about(p, "Season 4", "None watched", BAD["about"])
    play_line(p, None, "Resume", resume=True, line1="S3 E7  ·  24m left", line2="Ends 9:31")
    source_chip(p, False, "4K  HDR10", "Best match", "7 sources")


def series_long(p):
    shell(p, SIMPSONS, 2)
    season_tabs(p, SIMPSONS["tabs"], 30, False, "Episode 11 of 22")
    rail(p, SIMPSONS, 31, 8, 11, True)
    about(p, "Hail to the Teeth", "January 6, 2020  ·  24m", SIMPSONS["teeth"])
    play_line(p, None, line1="S31 E11", line2="Ends 9:31")
    source_chip(p, False, "Finding sources", "for S31 E11", "")


def series_sources(p):
    shell(p, BAD, 2)
    p.text("S3 E7  ·  One Minute", L, TABS_Y, 36, rgba(CREAM))
    tile(p, L, TILE_Y, 7, "One Minute", still(BAD["id"], 3, 7), progress=0.52, plain=True)
    p.text("May 3, 2010  ·  49m", 480, 634, 26, rgba(SAND), False)
    for i, row in enumerate(wrap(BAD["one_minute"], 28, 560, 5)):
        p.text(row, 480, 680 + i * 38, 28, rgba(CREAM, 0.94), False)
    source_list(p, BAD["sources"], 0, 3)
    play_line(p, None, "Resume", resume=True, line1="Best match, 4K HDR10", line2="24m left  ·  Ends 9:31", width=520)


def loading(p):
    shell(p, DUNE, 0)
    story(p, DUNE)
    source_message(p, "Finding sources", "", ghosts=True)
    play_line(p, "play", line1="Starting when a source is found", line2="Back cancels")


def empty(p):
    shell(p, DUNE, 0)
    story(p, DUNE)
    source_message(p, "No sources yet", "Nothing playable was listed for this film. New releases can take a few days.")
    play_line(p, "play", "Search again", "restart", line1="Nothing to play yet")


def error(p):
    shell(p, DUNE, 0)
    story(p, DUNE)
    source_message(p, "Couldn't reach the stream addon", "Check the TV's connection, then try again.", "alert")
    play_line(p, "play", "Try again", "restart", line1="No sources loaded")


def plain_title(p):
    shell(p, STRANGELOVE, 4)
    story(p, STRANGELOVE)
    source_list(p, STRANGELOVE["sources"])
    play_line(p, "play", line1="Best match, 4K HDR10", line2="Ends 10:42")


def states(p):
    tint = tint_of(BAD["id"])
    p.rect(0, 0, W, H, 0, tuple(b + t * 0.11 for b, t in zip((0.050, 0.028, 0.052), tint)) + (1.0,), (0.020, 0.011, 0.024, 1.0))
    glass(p, 48, 40, 1824, 1000, 32, tint)
    p.text("Episodes", 96, 92, 32, rgba(CREAM))
    cells = [
        ("Resting", dict()), ("Play uses this", dict(state="chosen")), ("Focused", dict(state="focus")),
        ("Part watched", dict(progress=0.52)), ("Watched", dict(watched=True)),
    ]
    for i, (label, kw) in enumerate(cells):
        x = 96 + i * 350
        tile(p, x, 130, 8 + i, BAD["seasons"][3][7 + i], still(BAD["id"], 3, 8 + i), **kw)
        p.text(label, x, 340, 26, rgba(SAND), False)
    tile(p, 96, 384, 14, "No picture", None)
    p.text("No picture", 96, 594, 26, rgba(SAND), False)
    tile(p, 446, 384, 15, "Not out yet", None, airs="Airs January 4")
    p.text("Not out yet", 446, 594, 26, rgba(SAND), False)

    p.text("Seasons", 820, 402, 32, rgba(CREAM))
    for i, (label, kind) in enumerate((("Resting", 0), ("Showing", 1), ("Focused", 2))):
        x = 820 + i * 170
        if kind == 2:
            fire(p, x, 440, 64, 56, 28)
        elif kind == 1:
            p.rect(x, 440, 64, 56, 28, rgba(RIM, 0.22), rgba(RIM, 0.16))
        p.text("3", x + 32, 468, 28, rgba((SAND, CREAM, INK)[kind]), kind > 0, 1)
        p.text(label, x, 530, 26, rgba(SAND), False)

    p.text("Play and start over", 1340, 402, 32, rgba(CREAM))
    fire(p, 1340, 434, 200, 68, 34)
    p.icon("play", 1393, 468, 34, rgba(INK))
    p.text("Play", 1422, 468, 30, rgba(INK))
    pane(p, 1560, 434, 68, 68, 34, wash=0.10)
    p.icon("restart", 1594, 468, 36, rgba(CREAM))
    fire(p, 1650, 434, 68, 68, 34)
    p.icon("restart", 1684, 468, 36, rgba(INK))

    p.text("Sources", 96, 672, 32, rgba(CREAM))
    s = DUNE["sources"]
    rows = [
        ("Resting", s[1], dict()), ("Best match, and what Play uses", s[0], dict(best=True, chosen=True)),
        ("Focused: OK plays it", s[2], dict(focused=True)), ("Your pick", s[6], dict(chosen=True)),
        ("Best match, when you picked another", s[0], dict(best=True)), ("Best match, focused", s[0], dict(best=True, focused=True)),
    ]
    for i, (label, src, kw) in enumerate(rows):
        x, y = 96 + (i % 2) * 880, 706 + (i // 2) * 112
        source_row(p, y, src, x=x, w=600, **kw)
        for j, line in enumerate(wrap(label, 26, 230, 2)):
            p.text(line, x + 624, y + (37 if len(wrap(label, 26, 230, 2)) == 1 else 21) + j * 32, 26, rgba(SAND), False)


SCREENS = {
    "movie": movie,
    "movie-source": movie_source,
    "movie-picked": movie_picked,
    "movie-plain-title": plain_title,
    "series": series,
    "series-play": series_play,
    "series-seasons": series_seasons,
    "series-long": series_long,
    "series-sources": series_sources,
    "sources-loading": loading,
    "sources-empty": empty,
    "sources-error": error,
    "states": states,
}


def render(name):
    p = Sheet()
    SCREENS[name](p)
    out = np.clip(p.px[..., :3], 0, 1)
    path = HERE / f"detail-{name}.png"
    Image.fromarray((out * 255 + 0.5).astype(np.uint8)).save(path, optimize=True)
    small = sorted({(size, label) for label, size, *_ in p.runs if size < 24})
    print(path.name, "TOO SMALL " + repr(small) if small else "")


def contrast(name):
    """Every string against the least helpful 3% of the pixels behind it."""
    p = Sheet(with_text=False)
    SCREENS[name](p)
    worst = {}
    for label, size, _, (x0, y0, x1, y1), col, a in p.runs:
        patch = p.px[max(0, int(y0)) : int(y1) + 1, max(0, int(x0)) : int(x1) + 1, :3].reshape(-1, 3)
        if not len(patch) or not label:
            continue
        order = np.argsort(kit.luminance(patch))
        n = max(1, len(order) * 3 // 100)
        for back in (patch[order[-n]], patch[order[n - 1]]):
            ink = np.array(col[:3]) * col[3] * a + back * (1 - col[3] * a)
            hi, lo = sorted((float(kit.luminance(ink)), float(kit.luminance(back))), reverse=True)
            worst[label] = min(worst.get(label, (99, 0)), ((hi + 0.05) / (lo + 0.05), size))
    low = sorted(worst.items(), key=lambda kv: kv[1][0])[:3]
    print(f"  {name:20}" + "   ".join(f"{r:4.1f} {label[:30]!r} {size}px" for label, (r, size) in low))


if __name__ == "__main__":
    want = sys.argv[1:]
    names = [n for n in SCREENS if not want or any(w in n for w in want)]
    for n in names:
        render(n)
    print("\nlowest contrast")
    for n in names:
        contrast(n)
