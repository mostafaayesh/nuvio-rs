"""Renders docs/mockups/detail-v2-*.png, the mockups for docs/DETAIL-REDESIGN-V2.md.

    python docs/mockups/make_detail_v2_mockups.py            # every mockup, then contrast and fill reports
    python docs/mockups/make_detail_v2_mockups.py series     # only names containing "series"

Needs Pillow, numpy and curl. Artwork comes from metahub.space once and is kept in <temp>/nuvio-detail-art
(or $NUVIO_ART); none is stored in the repository. Whatever cannot be fetched is drawn as missing art.

The Painter stand-in, art cache and title data come from make_detail_mockups.py (v1), which stays unchanged.
Sources, sizes, progress, times and the contents of Library are illustrative.
"""

import re
import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_controls_mockups as kit  # noqa: E402
import make_detail_mockups as v1  # noqa: E402
from make_controls_mockups import CREAM, FIRE, H, INK, RIM, SAND, STAR, W, rgba, text_w  # noqa: E402
from make_detail_mockups import BAD, DUNE, STRANGELOVE, fit, wrap  # noqa: E402

HERE = Path(__file__).resolve().parent
ICONS = HERE.parent.parent / "assets" / "icons"
BLACK = (0.0, 0.0, 0.0)

# ---- geometry (docs/DETAIL-REDESIGN-V2.md section 4) ------------------------------------------------

L, R = 96, 1824
ART_Y, ART_END = -43, 1037
ROW_Y, ROW_H, ROW_C = 952, 68, 986
GAP = 16
TEXT_W = 960
CREDITS_Y, STORY_END, STORY_STEP = 900, 846, 42
FACTS_S, LOGO_S = 474, 436
TABS_Y, TAB_H = 546, 52
TILE_W, TILE_H, TILE_STEP, TILE_Y = 324, 182, 351, 600
WORDS_Y = (826, 864, 898)
LIST_X, LIST_W, LIST_BOTTOM, LIST_ROW, LIST_PAD, LIST_ROWS = 1149, 675, 936, 76, 8, 6
PANEL = (0.078, 0.066, 0.070)

# (y, alpha) stops of the black that carries the words. Each pair is one Painter::rect.
FILM_RAMP = [(330, 0.0), (470, 0.12), (610, 0.38), (750, 0.64), (890, 0.88), (ART_END, 1.0)]
SERIES_RAMP = [(250, 0.0), (360, 0.10), (450, 0.40), (525, 0.78), (590, 1.0)]


# ---- artwork ----------------------------------------------------------------------------------------


@lru_cache(maxsize=None)
def picture(tid, w=1280, h=720):
    """What the GPU shows: a w x h texture, graded evenly, stretched to 1920 x 1080 with linear filtering."""
    im = v1.art(f"https://images.metahub.space/background/large/{tid}/img", f"{tid}-bg")
    if im is None:
        return None
    im = v1.cover(im, w, h).resize((W, H), Image.BILINEAR)
    return v1.as_float(im) * 0.88


@lru_cache(maxsize=None)
def still(tid, season, episode):
    im = v1.art(f"https://episodes.metahub.space/{tid}/{season}/{episode}/w780.jpg", f"{tid}-{season}-{episode}")
    return None if im is None else v1.as_float(v1.cover(im, TILE_W, TILE_H))


@lru_cache(maxsize=None)
def poster(tid):
    im = v1.art(f"https://images.metahub.space/poster/medium/{tid}/img", f"{tid}-poster")
    return None if im is None else v1.as_float(v1.cover(im, 216, 324))


@lru_cache(maxsize=None)
def icon_mask(name, px):
    if name == "chevron-up":
        return np.rot90(v1.icon_mask("chevron", px))
    if not name.startswith("bookmark"):
        return v1.icon_mask(name, px)
    path = re.search(r' d="([^"]+)"', (ICONS / f"{name}.svg").read_text(encoding="utf-8")).group(1)
    im = Image.new("L", (px * 8, px * 8), 0)
    pen = v1.ImageDraw.Draw(im)
    for i, part in enumerate(s for s in path.split("z") if s.strip()):
        n = [float(v) * px * 8 / 24 for v in re.findall(r"[\d.]+", part)]
        pen.polygon(list(zip(n[::2], n[1::2])), fill=0 if i else 255)
    return np.asarray(im.resize((px, px), Image.LANCZOS))


class Page(v1.Sheet):
    """v1's stand-in, plus a count of the pixels each draw touches."""

    white = False
    filled = 0

    def _over(self, at, rgb_premult, alpha):
        self.filled += int((alpha > 0.002).sum())
        super()._over(at, rgb_premult, alpha)

    def icon(self, name, cx, cy, px, col):
        self.mask(icon_mask(name, int(px)), cx - px / 2, cy - px / 2, col)


# ---- parts ------------------------------------------------------------------------------------------


def hero(p, title, ramp):
    """The picture at Home's scale and place, then black: a ramp up from the bottom and one corner."""
    img = None if title.get("no_art") else picture(title["id"])
    if p.white:
        img = np.full((H, W, 3), 0.88, np.float32)
    end = ramp[-1][0] if img is not None else 0
    p.rect(0, end, W, H - end, 0, rgba(BLACK))
    if img is None:
        return
    p.tex(img[-ART_Y : end - ART_Y], 0, 0)
    for (y0, a0), (y1, a1) in zip(ramp, ramp[1:]):
        p.rect(0, y0, W, y1 - y0, 0, rgba(BLACK, a0), rgba(BLACK, a1))
    top = 200 if end < 700 else 220
    p.grad4(0, top, 1360, end - top, rgba(BLACK, 0), rgba(BLACK, 0), rgba(BLACK, 0.96), rgba(BLACK, 0))


def top_bar(p, active, focused=None):
    v1.glass(p, 96, 36, 1728, 76, 38, FIRE, tinted=False)
    words = ("Home", "Movies", "Series", "Library", "Search", "Settings")
    x = 960 - (sum(text_w(s, 26) + 48 for s in words) + 30) / 2
    for i, s in enumerate(words):
        w = text_w(s, 26) + 48
        if i == focused:
            p.rect(x, 56, w, 40, 20, rgba(FIRE))
        elif i == active:
            p.rect(x, 56, w, 40, 20, rgba(RIM, 0.15))
        p.text(s, x + 24, 75, 26, rgba(INK if i == focused else CREAM if i == active else SAND))
        x += w + 6
    p.text("9:07", 1796, 75, 26, rgba(CREAM), True, 2)


def name_block(p, title, bottom):
    """The title's own logo, else its name. Returns nothing; everything hangs from `bottom`."""
    mark = None if title.get("no_logo") else v1.logo(title["id"])
    if mark is not None:
        p.tex(mark, L, bottom - mark.shape[0])
        return
    name = title["name"]
    size = next((s for s in range(68, 54, -2) if text_w(name, s) <= TEXT_W), None)
    rows = [name] if size else wrap(name, 54, TEXT_W, 3, True)
    for i, row in enumerate(rows):
        p.text(row, L, bottom - 24 - (len(rows) - 1 - i) * 62, size or 54, rgba(CREAM))


def facts_line(p, title, y, extra=""):
    x = L
    if title.get("rating"):
        p.icon("star", x + 13, y - 1, 28, rgba(STAR))
        x += 36 + p.text(title["rating"], x + 36, y, 28, rgba(CREAM)) + 24
    p.text("  ·  ".join(s for s in (title["facts"], extra) if s), x, y, 28, rgba(SAND), False)


def pairs(p, items, y, width):
    """Quiet label, then as many whole names as fit. Never half a name."""
    x = L
    for label, names in items:
        lw = text_w(label, 26, False) + 12
        names = names.split(", ")
        while names and text_w(", ".join(names), 26, False) > L + width - x - lw:
            names.pop()
        if not names:
            break
        p.text(label, x, y, 26, rgba(SAND), False)
        x += lw + p.text(", ".join(names), x + lw, y, 26, rgba(CREAM), False) + 32


def pill(p, x, icon, label, detail="", focused=False, main=False, off=False):
    """One button of the row. Returns the x where the next one starts."""
    w = pill_w(label, detail)
    fill = rgba(FIRE) if focused else rgba(RIM, 0.05 if off else 0.24 if main else 0.14)
    p.rect(x, ROW_Y, w, ROW_H, 34, fill)
    ink = rgba(INK) if focused else rgba(CREAM, 0.36 if off else 1)
    p.icon(icon, x + 42, ROW_C, 34, ink)
    if label:
        tw = p.text(label, x + 70, ROW_C, 28, ink)
        if detail:
            p.text(detail, x + 82 + tw, ROW_C, 26, ink if focused or off else rgba(SAND), False)
    return x + w + GAP


def pill_w(label, detail=""):
    if not label:
        return 84
    return round(70 + text_w(label, 28) + (12 + text_w(detail, 26, False) if detail else 0) + 32)


LIBRARY = {
    # state: (icon, label at rest, label when the remote arrives)
    False: ("bookmark", "Add to Library", "Add to Library"),
    True: ("bookmark-fill", "In Library", "Remove from Library"),
}


def actions(p, focus, play=("play", "Play", ""), saved=False, resume=False, just=False, library_off=False):
    x = pill(p, L, *play, focused=focus == "play", main=True)
    icon, rest, act = LIBRARY[saved]
    on = focus == "library"
    x = pill(p, x, icon, act if on and not just else rest, focused=on, off=library_off)
    if resume:
        on = focus == "restart"
        pill(p, x, "restart", "Start over" if on else "", focused=on)


def source_chip(p, text, detail, count, focused=False, opened=False, alert=False):
    """Right-hand end of the row. Its right edge never moves."""
    tail = f"{count} sources"
    lead = 46 if alert else 0
    w = round(30 + lead + text_w(text, 28) + 12 + text_w(detail, 26, False) + 28 + text_w(tail, 26, False) + 66)
    x = R - w
    p.rect(x, ROW_Y, w, ROW_H, 34, rgba(FIRE) if focused else rgba(RIM, 0.24 if opened else 0.14))
    a, b = (rgba(INK), rgba(INK)) if focused else (rgba(CREAM), rgba(SAND))
    if alert:
        p.icon("alert", x + 44, ROW_C - 1, 32, a)
    x += 30 + lead
    x += p.text(text, x, ROW_C, 28, a) + 12
    p.text(detail, x, ROW_C, 26, b, False)
    p.text(tail, R - 66, ROW_C, 26, b, False, 2)
    p.icon("chevron-up", R - 40, ROW_C, 28, a)


def status(p, text, detail="", alert=False, dots=False):
    """What stands in the chip's place when there is nothing to open: words only, no button."""
    x = R
    if dots:
        for i in range(3):
            p.disc(R - 5 - i * 18, ROW_C, 10, rgba(CREAM, (0.36, 0.62, 1.0)[i]))
        x -= 64
    if detail:
        x -= p.text(detail, x, ROW_C, 26, rgba(SAND), False, 2) + 14
    x -= p.text(text, x, ROW_C, 28, rgba(CREAM), True, 2)
    if alert:
        p.icon("alert", x - 30, ROW_C - 1, 32, rgba(CREAM))


def source_list(p, sources, focus, chosen=0, start=0):
    rows = min(LIST_ROWS, len(sources))
    h = 2 * LIST_PAD + rows * LIST_ROW
    top = LIST_BOTTOM - h
    p.rect(LIST_X, top, LIST_W, h, 28, rgba(PANEL))
    more = len(sources) > rows
    x, w = LIST_X + LIST_PAD, LIST_W - 2 * LIST_PAD - (14 if more else 0)
    for slot in range(rows):
        i, y = start + slot, top + LIST_PAD + slot * LIST_ROW
        text, detail, size = sources[i]
        text = " ".join(text.split())
        on = i == focus
        if on:
            p.rect(x, y, w, LIST_ROW, 22, rgba(FIRE))
        a, b = (rgba(INK), rgba(INK)) if on else (rgba(CREAM), rgba(SAND))
        if on:
            p.icon("play", x + 36, y + 38, 30, a)
        elif i == chosen:
            p.icon("check", x + 36, y + 38, 32, a)
        right, used = x + w - 24, 0
        if size:
            used = p.text(size, right, y + (25 if i == 0 else 38), 26, a, True, 2)
        if i == 0:
            used = max(used, p.text("Best match", right, y + (54 if size else 38), 24, b, False, 2))
        room = right - used - 20 - x - 72
        p.text(fit(text, 28, True, room), x + 72, y + (25 if detail else 38), 28, a)
        if detail:
            p.text(fit(detail, 24, False, room), x + 72, y + 54, 24, b, False)
    if more:
        track = h - 40
        p.rect(R - 14, top + 20 + track * start / len(sources), 4, track * rows / len(sources), 2, rgba(CREAM, 0.5))


def tabs(p, labels, active, focused, note):
    x = L + p.text("Season", L, TABS_Y, 28, rgba(SAND), False) + 18
    for i, s in enumerate(labels):
        w = max(60, text_w(s, 28) + 40)
        on = i == active
        if on:
            p.rect(x, TABS_Y - TAB_H / 2, w, TAB_H, 26, rgba(FIRE) if focused else rgba(RIM, 0.20))
        p.text(s, x + w / 2, TABS_Y, 28, rgba((INK if focused else CREAM) if on else SAND), on, 1)
        x += w + 8
    if note:
        p.text(note, R, TABS_Y, 26, rgba(SAND), False, 2)


def tile(p, x, y, number, name, img, state="rest", watched=False, progress=0.0, airs=None):
    grade = (1, 1, 1) if state != "rest" else (0.52,) * 3 if watched else (0.78,) * 3
    if img is not None and not airs:
        p.tex(img, x, y, 18, grade)
        p.rect(x, y + TILE_H - 92, TILE_W, 92, 18, rgba(BLACK, 0.0), rgba(BLACK, 0.92))
    else:
        p.rect(x, y, TILE_W, TILE_H, 18, rgba(RIM, 0.10))
        p.text(str(number), x + TILE_W / 2, y + 74, 64, rgba(CREAM, 0.34), True, 1)
    if state != "rest":
        col = FIRE if state == "focus" else CREAM
        p.ring(x - 9, y - 9, TILE_W + 18, TILE_H + 18, 27, 5, rgba(col))
    nx = x + 18
    nx += p.text(str(number), nx, y + TILE_H - 36, 26, rgba(CREAM)) + 12
    p.text(fit(name, 24, False, x + TILE_W - 16 - nx), nx, y + TILE_H - 36, 24, rgba(CREAM), False)
    if airs:
        p.text(airs, x + 18, y + 30, 24, rgba(CREAM))
    if watched:
        p.disc(x + TILE_W - 30, y + 30, 34, rgba(CREAM))
        p.icon("check", x + TILE_W - 30, y + 30, 24, rgba(INK))
    elif progress:
        p.rect(x + 18, y + TILE_H - 15, TILE_W - 36, 6, 3, rgba(CREAM, 0.30))
        p.rect(x + 18, y + TILE_H - 15, (TILE_W - 36) * progress, 6, 3, rgba(CREAM))


def rail(p, title, season, start, selected, state):
    names = title["seasons"][season]
    for slot in range(5):
        n = start + slot + 1
        if n > len(names):
            break
        tile(
            p, L + slot * TILE_STEP, TILE_Y, n, names[n - 1], still(title["id"], season, n),
            state if n == selected else "rest", n <= title["watched"].get(season, 0), title["partial"].get((season, n), 0.0),
        )


def episode_words(p, name, facts, words, width=R - L):
    w = p.text(fit(name, 32, True, width - 320), L, WORDS_Y[0], 32, rgba(CREAM))
    p.text(facts, L + w + 22, WORDS_Y[0] + 1, 26, rgba(SAND), False)
    for y, row in zip(WORDS_Y[1:], wrap(words, 26, width, 2)):
        p.text(row, L, y, 26, rgba(SAND), False)


def show_words(p, title, width=R - L):
    for y, row in zip(WORDS_Y, wrap(title["about"], 28, width, 2)):
        p.text(row, L, y, 28, rgba(CREAM), False)
    pairs(p, title["people"], WORDS_Y[2] + 2, width)


# ---- titles -----------------------------------------------------------------------------------------

DUNE = {**DUNE, "facts": "2024  ·  2h 47m  ·  Action, Adventure", "people": [
    ("Directed by", "Denis Villeneuve"), ("With", "Timothée Chalamet, Zendaya, Rebecca Ferguson")]}
BAD = {**BAD, "facts": "2008–2013  ·  5 seasons  ·  Crime, Drama", "people": [
    ("With", "Bryan Cranston, Aaron Paul, Anna Gunn")]}
STRANGE = {**STRANGELOVE, "no_art": False, "facts": "1964  ·  1h 35m  ·  Comedy, War", "people": [
    ("Directed by", "Stanley Kubrick"), ("With", "Peter Sellers, George C. Scott, Sterling Hayden")]}
BAD_NEW = {**BAD, "watched": {}, "partial": {}}

SAVED = [
    ("tt15239678", "Dune: Part Two", "Movie", "2024", 0.0), ("tt0903747", "Breaking Bad", "Series", "2008", 0.0),
    ("tt11280740", "Severance", "Series", "2022", 0.0), ("tt1856101", "Blade Runner 2049", "Movie", "2017", 0.44),
    ("tt0245429", "Spirited Away", "Movie", "2001", 0.0), ("tt9253284", "Andor", "Series", "2022", 0.0),
    ("tt0057012", STRANGELOVE["name"], "Movie", "1964", 0.0), ("tt2543164", "Arrival", "Movie", "2016", 0.0),
    ("tt2788316", "Shōgun", "Series", "2024", 0.0), ("tt6751668", "Parasite", "Movie", "2019", 0.0),
    ("tt1392190", "Mad Max: Fury Road", "Movie", "2015", 0.71), ("tt14452776", "The Bear", "Series", "2022", 0.0),
    ("tt0816692", "Interstellar", "Movie", "2014", 0.0),
]


# ---- screens ----------------------------------------------------------------------------------------


def film(p, title=DUNE, active=1, bar=None, ends="Ends 11:54"):
    hero(p, title, FILM_RAMP)
    top_bar(p, active, bar)
    rows = wrap(title["about"], 30, TEXT_W, 4) if title.get("about") else []
    first = STORY_END - STORY_STEP * (len(rows or "...") - 1)
    for i, row in enumerate(rows):
        p.text(row, L, first + i * STORY_STEP, 30, rgba(CREAM), False)
    if title.get("people"):
        pairs(p, title["people"], CREDITS_Y, TEXT_W)
    facts_line(p, title, first - 58, ends)
    name_block(p, title, first - 96)


def dune_chip(p, **kw):
    source_chip(p, "4K Dolby Vision", "Dolby Atmos", 10, **kw)


def movie(p):
    film(p)
    actions(p, "play")
    dune_chip(p)


def movie_add(p):
    film(p)
    actions(p, "library")
    dune_chip(p)


def movie_added(p):
    film(p)
    actions(p, "library", saved=True, just=True)
    dune_chip(p)


def movie_remove(p):
    film(p, ends="Ends 10:19")
    actions(p, "library", ("play", "Resume", "1h 12m left"), saved=True, resume=True)
    source_chip(p, "4K HDR10", "Your pick", 10)


def movie_resume(p):
    film(p, active=3, ends="Ends 10:19")
    actions(p, "play", ("play", "Resume", "1h 12m left"), saved=True, resume=True)
    source_chip(p, "4K HDR10", "Your pick", 10)


def movie_sources(p):
    film(p)
    actions(p, None)
    source_list(p, DUNE["sources"], 2)
    dune_chip(p, opened=True)


def movie_failed(p):
    film(p)
    actions(p, "play")
    source_chip(p, "That source didn't start", "Try another", 10, alert=True)


def movie_top_bar(p):
    film(p, bar=3)
    actions(p, None, saved=True)
    dune_chip(p)


def series_base(p, title, season=2, tab_focus=False, note="Episode 7 of 13"):
    hero(p, title, SERIES_RAMP)
    top_bar(p, 2)
    facts_line(p, title, FACTS_S)
    name_block(p, title, LOGO_S)
    if title.get("tabs"):
        tabs(p, title["tabs"], season, tab_focus, note)


RESUME = ("play", "Resume", "S3 E7  ·  24m left")


def bad_chip(p, **kw):
    source_chip(p, "4K HDR10", "DTS-HD 5.1", 7, **kw)


def series_new(p):
    series_base(p, BAD_NEW, 0, note="7 episodes  ·  2008")
    rail(p, {**BAD_NEW, "seasons": {1: ["Pilot", "Cat's in the Bag...", "...And the Bag's in the River", "Cancer Man", "Gray Matter"]}}, 1, 0, 1, "chosen")
    show_words(p, BAD_NEW)
    actions(p, "play", ("play", "Play", "S1 E1"))
    bad_chip(p)


def series_episode(p):
    series_base(p, BAD)
    rail(p, BAD, 3, 4, 7, "focus")
    episode_words(p, "One Minute", "May 3, 2010  ·  49m", BAD["one_minute"])
    actions(p, None, RESUME, saved=True, resume=True)
    bad_chip(p)


def series_seasons(p):
    series_base(p, BAD, 3, True, "13 episodes  ·  2011")
    rail(p, BAD, 4, 0, 0, "rest")
    show_words(p, BAD)
    actions(p, None, RESUME, saved=True, resume=True)
    bad_chip(p)


def series_sources(p):
    series_base(p, BAD, note="")
    rail(p, BAD, 3, 4, 7, "chosen")
    episode_words(p, "One Minute", "May 3, 2010  ·  49m", BAD["one_minute"], TEXT_W)
    actions(p, None, RESUME, saved=True, resume=True)
    source_list(p, BAD["sources"], 1)
    bad_chip(p, opened=True)


def series_empty(p):
    series_base(p, {**BAD, "tabs": None})
    p.text("No episodes listed yet", L, 640, 32, rgba(CREAM))
    p.text("They appear here as soon as the catalogue has them.", L, 684, 28, rgba(SAND), False)
    show_words(p, BAD)
    actions(p, "play", ("restart", "Check again", ""))


def loading(p):
    film(p, {**DUNE, "no_logo": True, "facts": "2024", "about": "", "people": None}, ends="")
    actions(p, "play", library_off=True)
    status(p, "Loading", dots=True)


def finding(p):
    film(p)
    actions(p, "play", ("play", "Starting soon", "Back cancels"))
    status(p, "Finding sources", dots=True)


def empty(p):
    film(p)
    actions(p, "play", ("restart", "Search again", ""), saved=True)
    status(p, "No sources yet", "New releases can take a few days")


def error(p):
    film(p)
    actions(p, "play", ("restart", "Try again", ""))
    status(p, "Couldn't reach the stream addon", "Check the TV's connection", alert=True)


def long_title(p):
    film(p, STRANGE, 4, ends="Ends 10:42")
    actions(p, "play")
    source_chip(p, "4K HDR10", "DTS-HD", 4)


def no_art(p):
    film(p, {**STRANGE, "no_art": True}, 4, ends="Ends 10:42")
    actions(p, "library")
    source_chip(p, "4K HDR10", "DTS-HD", 4)


def canvas(p):
    p.rect(0, 0, W, H, 0, tuple(b + t * 0.11 for b, t in zip((0.050, 0.028, 0.052), FIRE)) + (1.0,), (0.020, 0.011, 0.024, 1.0))


def library(p):
    canvas(p)
    top_bar(p, 3)
    p.text("Library", L, 168, 54, rgba(CREAM))
    p.text(f"{len(SAVED)} titles, newest first", R, 172, 26, rgba(SAND), False, 2)
    for i, (tid, name, kind, year, part) in enumerate(SAVED):
        x, y = L + (i % 7) * 252, 232 + (i // 7) * 406
        on, img = i == 3, poster(tid)
        if img is None:
            p.rect(x, y, 216, 324, 22, rgba((0.102, 0.059, 0.110), 0.94))
            p.text(name[0], x + 108, y + 162, 64, rgba(SAND), True, 1)
        else:
            p.tex(img, x, y, 22, (1, 1, 1) if on else (0.74, 0.78, 0.84))
        if part:
            p.rect(x, y + 244, 216, 80, 22, rgba(BLACK, 0), rgba(BLACK, 0.80))
            p.rect(x + 18, y + 298, 180, 6, 3, rgba(CREAM, 0.30))
            p.rect(x + 18, y + 298, 180 * part, 6, 3, rgba(CREAM))
        if on:
            p.ring(x - 9, y - 9, 234, 342, 31, 5, rgba(FIRE))
        p.text(fit(name, 24, True, 216), x, y + 350, 24, rgba(CREAM if on else SAND))
        p.text(f"{kind}  ·  {year}", x, y + 377, 24, rgba(SAND), False)


def library_empty(p):
    canvas(p)
    top_bar(p, 3)
    p.text("Library", L, 168, 54, rgba(CREAM))
    p.text("Nothing saved yet", L, 300, 36, rgba(CREAM))
    p.icon("bookmark", L + 15, 354, 30, rgba(SAND))
    p.text("Open any movie or series and choose Add to Library.", L + 44, 354, 28, rgba(SAND), False)
    w = text_w("Browse movies", 28) + 72
    p.rect(L, 404, w, ROW_H, 34, rgba(FIRE))
    p.text("Browse movies", L + w / 2, 438, 28, rgba(INK), True, 1)


def compare(p):
    """The same part of the same picture, before and after, then both six times larger."""
    p.rect(0, 0, W, H, 0, (0.03, 0.026, 0.028, 1.0))
    before, after = Page(), Page()
    before.rect(0, 0, W, H, 0, (0.02, 0.011, 0.024, 1.0))
    sky = v1.backdrop(BAD["id"])
    if sky is not None:
        before.tex(sky, 0, 0)
    before.tex(v1.dissolve(), 0, v1.HERO_H - 118)
    hero(after, BAD, SERIES_RAMP)
    x0, y0, w, h = 760, 130, 840, 430
    zx, zy, zw, zh, k = 1180, 416, 140, 62, 6
    for i, (page, label, detail) in enumerate((
        (before, "Before", "Half-size art with hard pixels, under a noise texture"),
        (after, "After", "Smooth art, plain fade to black"),
    )):
        x = 96 + i * 888
        p.text(label, x, 66, 36, rgba(CREAM))
        p.text(detail, x + text_w(label, 36) + 20, 67, 26, rgba(SAND), False)
        p.tex(page.px[y0 : y0 + h, x0 : x0 + w, :3], x, 104, 18)
        p.ring(x + zx - x0 - 3, 104 + zy - y0 - 3, zw + 6, zh + 6, 6, 3, rgba(CREAM))
        big = np.repeat(np.repeat(page.px[zy : zy + zh, zx : zx + zw, :3], k, 0), k, 1)
        p.tex(big, x, 570, 18)
        p.text("The outlined part, 6 times larger", x, 984, 26, rgba(SAND), False)


def states(p):
    """Every button, chip and tile state. Buttons are drawn at the row, then this sheet moves the row."""
    global ROW_Y, ROW_C
    keep = ROW_Y, ROW_C
    p.rect(0, 0, W, H, 0, rgba(BLACK))

    def at(y):
        global ROW_Y, ROW_C
        ROW_Y, ROW_C = y, y + 34

    def label(s, x, y):
        p.text(s, x, y, 26, rgba(SAND), False)

    p.text("Library button", L, 60, 32, rgba(CREAM))
    cells = [("Not saved", "bookmark", "Add to Library", False), ("Remote on it", "bookmark", "Add to Library", True),
             ("Just added", "bookmark-fill", "In Library", True), ("Saved", "bookmark-fill", "In Library", False),
             ("Remote comes back", "bookmark-fill", "Remove from Library", True)]
    x = L
    for text, icon, words, on in cells:
        at(92)
        label(text, x, 190)
        x = pill(p, x, icon, words, focused=on) + 24

    p.text("Play", L, 264, 32, rgba(CREAM))
    at(296)
    x = L
    for icon, words, detail, on in (("play", "Play", "", True), ("play", "Play", "S1 E1", False), ("play", "Resume", "1h 12m left", True),
                                    ("restart", "Try again", "", True)):
        x = pill(p, x, icon, words, detail, on, True) + 8
    x = pill(p, x + 40, "restart", "") + 8
    pill(p, x, "restart", "Start over", focused=True)

    p.text("Source", L, 436, 32, rgba(CREAM))
    global R
    right = R
    for y, r, draw in ((468, 860, lambda: dune_chip(p)), (468, 1720, lambda: dune_chip(p, focused=True)),
                       (556, 860, lambda: source_chip(p, "4K HDR10", "Your pick", 10)), (556, 1720, lambda: status(p, "Finding sources", dots=True)),
                       (644, 860, lambda: status(p, "No sources yet", "New releases can take a few days")),
                       (644, 1720, lambda: source_chip(p, "That source didn't start", "Try another", 10, alert=True))):
        at(y)
        R = r
        draw()
    R = right

    p.text("Episodes", L, 776, 32, rgba(CREAM))
    names = BAD["seasons"][3]
    for i, (text, kw) in enumerate((("Resting", {}), ("Play will use this", dict(state="chosen")), ("Remote on it", dict(state="focus")),
                                    ("Part watched", dict(progress=0.52)), ("Watched", dict(watched=True)))):
        x = L + i * TILE_STEP
        tile(p, x, 818, 8 + i, names[7 + i], still(BAD["id"], 3, 8 + i), **kw)
        label(text, x, 1036)
    ROW_Y, ROW_C = keep


SCREENS = {
    "movie": movie,
    "movie-add": movie_add,
    "movie-added": movie_added,
    "movie-remove": movie_remove,
    "movie-resume": movie_resume,
    "movie-sources": movie_sources,
    "movie-failed": movie_failed,
    "movie-top-bar": movie_top_bar,
    "movie-long-title": long_title,
    "movie-no-art": no_art,
    "series-new": series_new,
    "series-episode": series_episode,
    "series-seasons": series_seasons,
    "series-sources": series_sources,
    "series-no-episodes": series_empty,
    "loading": loading,
    "finding-sources": finding,
    "no-sources": empty,
    "error": error,
    "library": library,
    "library-empty": library_empty,
    "states": states,
    "banner-before-after": compare,
}


def render(name):
    p = Page()
    SCREENS[name](p)
    path = HERE / f"detail-v2-{name}.png"
    Image.fromarray((np.clip(p.px[..., :3], 0, 1) * 255 + 0.5).astype(np.uint8)).save(path, optimize=True)
    small = sorted({(size, label) for label, size, *_ in p.runs if size < 24})
    cut = [label for label, _, _, (x0, _, x1, y1), *_ in p.runs if x0 < L - 1 or x1 > R + 1 or y1 > 1052]
    print(path.name, f"TOO SMALL {small}" if small else "", f"OUTSIDE {cut}" if cut else "")


def contrast(name, white):
    """Every string against the least helpful 3% of the pixels behind it."""
    p = Page(with_text=False)
    p.white = white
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
    print(f"  {name:20}" + "   ".join(f"{r:4.1f} {label[:28]!r} {size}px" for label, (r, size) in low))


def fill():
    """Pixels touched, both versions, counted by the same stand-in."""
    print("\nfilled, in millions of pixels")
    for label, draw in (("v1 movie", v1.movie), ("v2 movie", movie), ("v2 movie, sources", movie_sources),
                        ("v1 series", v1.series), ("v2 series", series_episode), ("v2 series, sources", series_sources)):
        p = Page()
        draw(p)
        print(f"  {label:20} {p.filled / 1e6:.2f}")


if __name__ == "__main__":
    want = sys.argv[1:]
    names = [n for n in SCREENS if not want or any(w in n for w in want)]
    for n in names:
        render(n)
    print("\nlowest contrast")
    for n in names:
        if n != "banner-before-after":
            contrast(n, False)
    print("\nlowest contrast if the picture were plain white")
    for n in names:
        if n.startswith(("movie", "series")) and n != "movie-no-art":
            contrast(n, True)
    if not want:
        fill()
