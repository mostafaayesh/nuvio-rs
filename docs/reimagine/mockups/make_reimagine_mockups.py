"""Renders docs/reimagine/mockups/*.png, the mockups for docs/reimagine/UI-REIMAGINE.md.

    python docs/reimagine/mockups/make_reimagine_mockups.py            # every mockup, then the checks
    python docs/reimagine/mockups/make_reimagine_mockups.py home       # only names containing "home"
    python docs/reimagine/mockups/make_reimagine_mockups.py --check    # only the checks
    python docs/reimagine/mockups/make_reimagine_mockups.py --drawn    # never use real artwork

Needs Pillow and numpy. Never touches the network. Real artwork is used only if the older generators already left it
in <temp>/nuvio-detail-art (or $NUVIO_ART); anything missing is drawn from a fixed seed. Same inputs, same bytes.

Reuses the Painter stand-in and parts of docs/mockups without changing them. Every shape is one the real Painter has.
Sources, sizes, progress, times, episode dates, the sign-in code and everyone's history are illustrative.
"""

import math
import sys
import zlib
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image

sys.dont_write_bytecode = True
OUT = Path(__file__).resolve().parent
ROOT = OUT.parent.parent.parent
sys.path.insert(0, str(ROOT / "docs" / "mockups"))
import make_controls_mockups as kit  # noqa: E402
import make_detail_mockups as v1  # noqa: E402
import make_detail_v2_mockups as v2  # noqa: E402
import make_playback_v4_mockups as v4  # noqa: E402
import make_skip_mockups as skip  # noqa: E402
from make_controls_mockups import CREAM, FIRE, H, INK, RIM, SAND, STAR, W, rgba, text_w  # noqa: E402
from make_detail_mockups import fit, wrap  # noqa: E402

DRAWN = "--drawn" in sys.argv

# ---- geometry and tokens (UI-REIMAGINE.md section 2) ------------------------------------------------

GROUND = (0.020, 0.011, 0.024)
PANEL = (0.078, 0.066, 0.070)
L, R = 96, 1824
COL, PW, PH, GAP = 252, 216, 324, 36
CARD_W = 720
BAR_Y, BAR_H, BAR_C = 40, 68, 74
NAME_Y, FACTS_Y, CHIPS_Y = 178, 230, 298
ROW1, ROW2 = 348, 708
SHELF_NAME, SHELF_Y, NEXT_NAME, NEXT_Y = 556, 588, 958, 992
HOME_RAMP = [(300, 0.0), (400, 0.16), (490, 0.52), (570, 0.88), (640, 1.0)]
BROWSE_RAMP = [(60, 0.0), (150, 0.18), (240, 0.55), (320, 0.90), (372, 1.0)]
RING_OUT, RING_W = 8, 5
WORDS = ("Home", "Movies", "Series", "Library", "Search", "Settings")


# ---- artwork: the cache if it is there, else a drawn stand-in ---------------------------------------


def drawn(name):
    """A flat printed scene in Dusk inks: two bands and a disc, chosen by the name."""
    seed = zlib.crc32(name.encode())
    w, h = (320, 480) if name.endswith("poster") else (640, 360)
    hue = np.array([(0.71, 0.31, 0.25), (0.14, 0.30, 0.35), (0.43, 0.17, 0.22), (0.20, 0.22, 0.32), (0.93, 0.57, 0.32)][seed % 5])
    y, x = np.mgrid[0:h, 0:w] / h
    px = hue * (1 - 0.7 * y[..., None]) + 0.03
    cx, cy, r = 0.2 + (seed >> 4) % 50 / 100 * w / h, 0.25 + (seed >> 9) % 20 / 100, 0.10 + (seed >> 14) % 9 / 100
    px[np.hypot(x - cx, y - cy) < r] = (1.0, 0.87, 0.65)
    px[y > 0.72 + 0.04 * np.sin(x * 5 + seed % 7)] = hue * 0.22
    return Image.fromarray((np.clip(px, 0, 1) * 255).astype(np.uint8))


@lru_cache(maxsize=None)
def art(_url, name):
    if not DRAWN:
        try:
            im = Image.open(v1.ART / name)
            im.load()
            return im
        except (OSError, ValueError):
            pass
    return None if name.endswith("logo") else drawn(name)


v1.art = art


@lru_cache(maxsize=None)
def rest(tid):
    """The Dusk rest grade that Painter::tex_rest applies in the shader."""
    px = v2.poster(tid)
    luma = (px @ np.array((0.2126, 0.7152, 0.0722), np.float32))[..., None]
    return np.clip((luma + 0.70 * (px - luma)) * (0.68, 0.735, 0.80) + np.array((5, 9, 14)) / 255, 0, 1).astype(np.float32)


class Page(v2.Page):
    """v2's stand-in, with artwork that may run off the edge and that obeys the layer's alpha."""

    stage = bar = True

    def tex(self, img, x, y, rad=0.0, tint=(1, 1, 1), alpha=1.0):
        h, w = img.shape[:2]
        x, y = round(x), round(y)
        x0, y0, x1, y1 = max(x, 0), max(y, 0), min(x + w, W), min(y + h, H)
        if x1 <= x0 or y1 <= y0:
            return
        ys, xs = np.mgrid[y0:y1, x0:x1].astype(np.float32) + 0.5
        cover = np.full(xs.shape, alpha * self.a, np.float32)
        if rad:
            cover *= np.clip(0.5 - self._sd(xs, ys, x, y, w, h, rad)[0], 0, 1)
        img = img[y0 - y : y1 - y, x0 - x : x1 - x]
        a = cover * (img[..., 3] if img.shape[2] == 4 else 1.0)
        self._over((slice(y0, y1), slice(x0, x1)), img[..., :3] * np.array(tint, np.float32) * cover[..., None], a)

    def grad4(self, x, y, w, h, *corners):
        super().grad4(x, y, w, h, *[(*c[:3], c[3] * self.a) for c in corners])

    def lay(self, other, dy=0, alpha=1.0):
        """Another layer over this one, moved by whole pixels."""
        px = np.zeros_like(other.px)
        dy = round(dy)
        px[max(dy, 0) : H + min(dy, 0)] = other.px[max(-dy, 0) : H - max(dy, 0)]
        self.px = px * alpha + self.px * (1 - px[..., 3:] * alpha)


# ---- shared parts -----------------------------------------------------------------------------------


def lerp(a, b, t):
    return a + (b - a) * t


def out_cubic(t):
    return 1 - (1 - min(max(t, 0), 1)) ** 3


def stage(p, tid, ramp, corner=1360, alpha=1.0):
    """One picture at one scale and place on every page. Only the darkness in front of it changes."""
    end = ramp[-1][0]
    p.rect(0, 0, W, H, 0, rgba(GROUND))
    img = np.full((H, W, 3), 0.88, np.float32) if p.white else v2.picture(tid)
    if img is None:
        return
    p.tex(img[-v2.ART_Y : end - v2.ART_Y], 0, 0, alpha=alpha)
    for (y0, a0), (y1, a1) in zip(ramp, ramp[1:]):
        p.rect(0, y0, W, y1 - y0, 0, rgba(GROUND, a0), rgba(GROUND, a1))
    if corner:
        p.grad4(0, 0, corner, end, rgba(GROUND, 0.30), rgba(GROUND, 0), rgba(GROUND, 0.92), rgba(GROUND, 0))


def canvas(p, tint=FIRE):
    top = tuple(b + t * 0.07 for b, t in zip((0.034, 0.020, 0.036), tint))
    p.rect(0, 0, W, H, 0, rgba(top), rgba(GROUND))


def hero(p, title, ramp):
    if p.stage:
        stage(p, title["id"], ramp) if not title.get("no_art") else canvas(p)


def pill_boxes():
    x = 960 - (sum(text_w(s, 26) + 48 for s in WORDS) + 30) / 2
    out = []
    for s in WORDS:
        w = text_w(s, 26) + 48
        out.append((x, w))
        x += w + 6
    return out


def top_bar(p, active, focused=None, at=None):
    """Glass that hugs the words, and a second small pane for the clock. Nothing between them."""
    if not p.bar:
        return
    boxes = pill_boxes()
    x0, x1 = boxes[0][0] - 14, sum(boxes[-1]) + 14
    v1.glass(p, x0, BAR_Y, x1 - x0, BAR_H, 34, FIRE, tinted=False)
    v1.glass(p, R - 116, BAR_Y, 116, BAR_H, 34, FIRE, tinted=False)
    if focused != active:
        p.rect(boxes[active][0], 54, boxes[active][1], 40, 20, rgba(RIM, 0.17))
    if focused is not None:
        x, w = at or boxes[focused]
        p.rect(x, 54, w, 40, 20, rgba(FIRE))
    for i, (s, (x, _)) in enumerate(zip(WORDS, boxes)):
        p.text(s, x + 24, BAR_C, 26, rgba(INK if i == focused else CREAM if i == active else SAND))
    p.text("9:07", R - 58, BAR_C, 26, rgba(CREAM), True, 1)


v2.BLACK, v2.hero, v2.top_bar = GROUND, hero, top_bar


def glass(p, x, y, w, h, rad, tint, tinted=True):
    """lamplight::glass_impl with the shadow 4 px below instead of 10, so it never shows as a second edge."""
    p.rect(x, y + 4, w, h, rad, (0.01, 0.004, 0.012, 0.30), (0.01, 0.004, 0.012, 0.42))
    top, bot = (0.22, 0.14, 0.19), (0.11, 0.065, 0.12)
    if tinted:
        top = tuple(c * 0.80 + t * 0.124 for c, t in zip(top, tint))
        bot = tuple(c * 0.84 + t * 0.08 for c, t in zip(bot, tint))
    p.rect(x, y, w, h, rad, rgba(top, 0.80 if tinted else 0.62), rgba(bot, 0.88 if tinted else 0.74), rim=rgba(RIM, 0.12), rim_top=0.34, rim_w=1.4)
    p.rect(x + 2, y + 2, w - 4, h * 0.55, rad - 2, rgba(RIM, 0.085), rgba(RIM, 0.0))


v1.glass = glass


def ring(p, x, y, w, h, rad, col=FIRE):
    p.ring(x - RING_OUT, y - RING_OUT, w + 2 * RING_OUT, h + 2 * RING_OUT, rad + RING_OUT, RING_W, rgba(col))


def progress(p, x, y, w, part):
    p.rect(x, y, w, 6, 3, rgba(CREAM, 0.30))
    p.rect(x, y, w * part, 6, 3, rgba(CREAM))


def poster(p, x, y, t, lit=False):
    """Never a lone letter: a title without a picture shows its name."""
    if t.get("bare"):
        p.rect(x, y, PW, PH, 22, rgba(RIM, 0.16 if lit else 0.10))
        rows = wrap(t["name"], 28, PW - 40, 5, True)
        for i, row in enumerate(rows):
            p.text(row, x + 20, y + 40 + i * 36, 28, rgba(CREAM if lit else SAND))
    else:
        p.tex(v2.poster(t["id"]) if lit else rest(t["id"]), x, y, 22)
    if t.get("part"):
        p.rect(x, y + PH - 84, PW, 84, 22, rgba(GROUND, 0), rgba(GROUND, 0.85))
        progress(p, x + 18, y + PH - 24, PW - 36, t["part"])
    if t.get("new"):
        p.rect(x + 14, y + PH - 54, 74, 40, 20, rgba(CREAM))
        p.text("New", x + 51, y + PH - 34, 24, rgba(INK), True, 1)
    if t.get("seen"):
        p.disc(x + PW - 32, y + 32, 36, rgba(CREAM))
        p.icon("check", x + PW - 32, y + 32, 26, rgba(INK))


def facts(p, t, x, y, extra="", size=28):
    if t.get("rating"):
        p.icon("star", x + 13, y - 1, size, rgba(STAR))
        x += 36 + p.text(t["rating"], x + 36, y, size, rgba(CREAM)) + 24
    p.text("  ·  ".join(s for s in (t["facts"], extra) if s), x, y, size, rgba(SAND), False)


def open_card(p, x, y, t, col=FIRE, slide=0):
    """The signature: the title in focus opens. Three columns wide, always."""
    glass(p, x, y, CARD_W, PH, 28, v1.tint_of(t["id"]))
    p.tex(v2.poster(t["id"]), x + slide, y, 28)
    if col:
        ring(p, x, y, CARD_W, PH, 28, col)
    tx, width = x + PW + 32, CARD_W - PW - 64
    names = wrap(t["name"], 38, width, 2, True)
    for i, row in enumerate(names):
        p.text(row, tx, y + 44 + i * 44, 38, rgba(CREAM))
    y2 = y + 44 * len(names) + 46
    p.text(fit(t["facts"], 26, False, width), tx, y2, 26, rgba(SAND), False)
    # Something you already started needs a reminder of when, not a synopsis.
    for i, row in enumerate([t["when"]] if t.get("when") else wrap(t["about"], 26, width, 4 - len(names))):
        p.text(row, tx, y2 + 44 + i * 34, 26, rgba(CREAM if t.get("new") else SAND), False)
    if t.get("part"):
        progress(p, tx, y + 254, width, t["part"])
    w = p.text(t["go"], tx, y + 288, 28, rgba(CREAM))
    p.text(t.get("left", ""), tx + w + 14, y + 288, 26, rgba(SAND), False)


def chips(p, x, y, labels, active, focused=None):
    for i, s in enumerate(labels):
        w = text_w(s, 26) + 44
        on = i == focused
        if on or i == active:
            p.rect(x, y - 24, w, 48, 24, rgba(FIRE) if on else rgba(RIM, 0.20))
        p.text(s, x + 22, y, 26, rgba(INK if on else CREAM if i == active else SAND), on or i == active)
        x += w + 8


def grid(p, titles, focus, x=L, cols=7, lamp=True, chosen=False, top=ROW1):
    for i, t in enumerate(titles):
        px, py = x + i % cols * COL, top + i // cols * (PH + GAP)
        poster(p, px, py, t, i == focus)
    if focus is not None and lamp:
        ring(p, x + focus % cols * COL, top + focus // cols * (PH + GAP), PW, PH, 22, CREAM if chosen else FIRE)


def header(p, t, x=L, extra="", width=1200):
    """The grid's caption. It answers "what is this?" in one place, at a size a sofa can read."""
    p.text(fit(t["name"], 50, True, width), x, NAME_Y, 50, rgba(CREAM))
    facts(p, t, x, FACTS_Y, extra)


def button(p, x, y, label, focused=False, h=68):
    w = text_w(label, 28) + 72
    p.rect(x, y, w, h, h / 2, rgba(FIRE) if focused else rgba(RIM, 0.14))
    p.text(label, x + w / 2, y + h / 2, 28, rgba(INK if focused else CREAM), True, 1)
    return x + w + 16


# ---- titles -----------------------------------------------------------------------------------------


def title(tid, name, line, rating="", about="", go="Play", **kw):
    return {"id": f"tt{tid}", "name": name, "facts": line, "rating": rating, "about": about, "go": go, **kw}


DUNE = title("15239678", "Dune: Part Two", "2024  ·  2h 47m  ·  Action, Adventure", "8.4", v1.DUNE["about"], "Resume", left="1h 12m left", part=0.57)
BAD = title("0903747", "Breaking Bad", "2008–2013  ·  5 seasons  ·  Crime, Drama", "9.5", v1.BAD["about"], "Resume", left="S3 E7  ·  24m left", part=0.52)
SEVERANCE = title("11280740", "Severance", "2022  ·  2 seasons  ·  Drama, Mystery", "8.7",
                  "Mark leads a team of office workers whose memories have been surgically divided between their work and personal lives.")
BLADE49 = title("1856101", "Blade Runner 2049", "2017  ·  2h 44m  ·  Action, Drama", "8.0",
                "A new blade runner digs up a long-buried secret that could bring down what is left of society.", left="Ends 11:51")
BLADE = title("0083658", "Blade Runner", "1982  ·  1h 57m  ·  Action, Drama", "8.1")
ARRIVAL = title("2543164", "Arrival", "2016  ·  1h 56m  ·  Drama, Mystery", "7.9",
                "A linguist works with the military to talk to the crews of twelve spacecraft that have appeared around the world.")
INTER = title("0816692", "Interstellar", "2014  ·  2h 49m  ·  Adventure, Drama", "8.7")
BEAR, ANDOR, SHOGUN = (title(*a) for a in (("14452776", "The Bear", ""), ("9253284", "Andor", ""), ("2788316", "Shōgun", "")))


def ids(*tids):
    return [title(t, "", "") for t in tids]


FILMS = [DUNE | {"part": 0}, INTER, BLADE, *ids("6751668"), BLADE49, *ids("1392190", "0245429"),
         *ids("2582802", "0113277", "0078748", "2278388", "1375666", "6710474"), title("0", "The Body in the Snow", "", bare=True)]
SHOWS = [BAD | {"part": 0}, SEVERANCE, SHOGUN, ANDOR, BEAR, title("7366338", "", "", seen=True), *ids("0306414"),
         *ids("2861424", "3032476", "3581920", "5753856", "2442560", "0141842", "2085059")]
SAVED = [ARRIVAL, DUNE, SEVERANCE | {"new": True}, BAD, BLADE49 | {"part": 0.44}, *ids("0245429"), ANDOR, *ids("1392190"), SHOGUN, *ids("6751668"), BEAR, INTER, *ids("0057012")]
VILLENEUVE = [BLADE49, ARRIVAL, *ids("3397884", "1392214", "1160419", "2316411", "1255953")]
SCIFI = [INTER, BLADE, *ids("0078748", "1375666", "6710474", "1392190", "0133093", "0088763", "12042730")]
FOUND = [BLADE, BLADE49, *ids("0947798", "1825683", "2085059", "0120611", "7349662"), title("1", "Blackwater Station", "", bare=True)]


# ---- Home -------------------------------------------------------------------------------------------

WOE = SEVERANCE | {"facts": "S2 E4  ·  Woe's Hollow", "when": "New episode, out yesterday", "new": True, "left": "50m"}
MINUTE = BAD | {"facts": "S3 E7  ·  One Minute", "when": "Watched on Sunday", "left": "24m left"}
KEEP = [WOE, DUNE | {"when": "Watched last night"}, MINUTE, BEAR | {"part": 0.8}, ANDOR, *ids("1392190"), BLADE | {"part": 0.3}]
UNSEEN = [ARRIVAL, *ids("2582802", "2788316", "0113277", "6751668", "0245429", "2278388")]
FIRST = [BLADE49, DUNE | {"part": 0, "go": "Play"}, INTER, *ids("6751668", "0245429", "1375666", "1392190")]


# Real answers from Cinemeta on 31 December 2026, after the filters in UI-REIMAGINE.md section 4.
TOP_SHOWS = ids("33043892", "9813792", "11691774", "4406178", "0944947", "16358384", "31938062", "13016388")
TOP_FILMS = [*FIRST, *ids("0099785", "0241527", "2278388", "0111161", "0120737", "0075148")]
RATED_FILMS = ids("0111161", "0120737", "0060196", "0075148", "0059742", "1205489", "6751668", "0245429")
NEW_FILMS = ids("2056785", "34890576", "45368240", "31450459", "38058097", "6262770")
NEW_SHOWS = ids("23148340", "23112594", "11540908", "21097264", "33539520", "26545992")
FAMILY = ids("4729430", "0038650", "0085334", "0104940", "0319343", "0099785", "0241527")
CRIME = ids("4687880", "31510819", "1196946", "5875444", "0773262", "0141842", "27846061")


def skeleton(p, y, n=7):
    for i in range(n):
        p.rect(L + i * COL, y, PW, PH, 22, rgba(RIM, 0.07))


def shelf(p, titles, focus, slide=0.0, lamp=FIRE):
    """The row slides through one open slot. A 60 px sliver on each side says there is more."""
    if focus:
        poster(p, L - COL + slide * COL, SHELF_Y, titles[focus - 1])
    for k, t in enumerate(titles[focus + 1 : focus + 6]):
        poster(p, L + (3 + k) * COL + slide * COL, SHELF_Y, t)
    open_card(p, L, SHELF_Y, titles[focus], lamp)


def home(p, focus=1, slide=0.0, lamp=FIRE, bar=None, picture=None, alpha=1.0, row=("Keep watching", KEEP), below=("From your library", UNSEEN)):
    titles = row[1]
    if p.stage:
        stage(p, picture or titles[focus]["id"], HOME_RAMP, 0, alpha)
    top_bar(p, 0, bar)
    p.text(row[0], L, SHELF_NAME, 32, rgba(CREAM))
    shelf(p, titles, focus, slide, lamp)
    p.text(below[0], L, NEXT_NAME, 28, rgba(SAND))
    if below[1] is None:
        skeleton(p, NEXT_Y)
    for i, t in enumerate(below[1] or ()):
        poster(p, L + i * COL, NEXT_Y, t)


def home_first(p):
    home(p, 0, row=("Popular movies", FIRST), below=("Popular series", TOP_SHOWS))


def home_new_episode(p):
    home(p, 0)


# ---- Movies, Series, Library ------------------------------------------------------------------------

MOVIE_CHIPS = ("Popular", "New", "Highly rated", "Action", "Comedy", "Crime", "Drama", "Horror", "Sci-Fi", "Thriller")


def browse(p, active, t, labels, titles, focus, extra="", chip=None, bar=None, on=0, lamp=True, picture=None):
    stage(p, picture or t["id"], BROWSE_RAMP)
    top_bar(p, active, bar)
    header(p, t, extra=extra)
    chips(p, L, CHIPS_Y, labels, on, chip)
    grid(p, titles, focus, lamp=lamp, chosen=chip is not None or bar is not None)


def movies(p, lamp=True, focus=4, picture=None):
    browse(p, 1, FILMS[focus], MOVIE_CHIPS, FILMS, focus, lamp=lamp, picture=picture)


def series(p):
    browse(p, 2, SEVERANCE, ("Popular", "New", "Highly rated", "Action", "Comedy", "Crime", "Drama", "Mystery", "Sci-Fi"), SHOWS, 1, "Next: S2 E4")


LIBRARY_CHIPS = ("Saved 13", "Watching 5", "Watched 24")


def library(p):
    browse(p, 3, ARRIVAL, LIBRARY_CHIPS, SAVED, 0)


# ---- Detail -----------------------------------------------------------------------------------------

GROUPS = ("Dolby Vision 2", "4K 3", "1080p 4", "Other 1")
IN_GROUP = [("Dolby Atmos, Blu-ray remux", "Largest file", "84.2 GB"), ("Dolby Atmos, Web", "Smaller file", "27.6 GB")]


def more_below(p):
    """The only sign that Down leads somewhere."""
    w = text_w("More like this", 24, False) + 34
    p.text("More like this", 960 - w / 2, 1038, 24, rgba(SAND), False)
    p.mask(v2.icon_mask("chevron-up", 24)[::-1], 960 + w / 2 - 24, 1026, rgba(SAND))


def film(p, focus="play"):
    v2.film(p, v2.DUNE)
    v2.actions(p, focus, ("play", "Resume", "1h 12m left"), saved=True, resume=True)
    v2.source_chip(p, "4K Dolby Vision", "Dolby Atmos", 10, opened=focus is None)
    more_below(p)


def film_unavailable(p):
    """Nothing to play: the one useful thing left is to keep it."""
    v2.film(p, {**ARRIVAL, "people": [("Directed by", "Denis Villeneuve"), ("With", "Amy Adams, Jeremy Renner, Forest Whitaker")]}, ends="")
    x = v2.pill(p, L, "bookmark", "Add to Library", focused=True, main=True)
    v2.pill(p, x, "restart", "Check again")
    v2.status(p, "Nothing to play yet", "New releases can take a few weeks")
    more_below(p)


def after_film(p):
    """A film has ended, or Down from its page. The grid's own layout, with two named rows."""
    t = VILLENEUVE[0]
    stage(p, t["id"], BROWSE_RAMP)
    top_bar(p, 1)
    header(p, t)
    p.text("You finished Dune: Part Two.  More from Denis Villeneuve", L, 288, 28, rgba(CREAM))
    for i, u in enumerate(VILLENEUVE):
        poster(p, L + i * COL, 326, u, i == 0)
    ring(p, L, 326, PW, PH, 22)
    p.text("More science fiction", L, 682, 28, rgba(SAND))
    for i, u in enumerate(SCIFI[:7]):
        poster(p, L + i * COL, 712, u)


def source_sheet(p, focus=0, group=0, group_focus=False):
    """Quality across the top, and only what differs in the rows. Three columns wide, like every pane."""
    x, h = R - CARD_W, 16 + 72 + 88 * len(IN_GROUP) + 8
    y = 936 - h
    p.rect(x, y, CARD_W, h, 28, rgba(PANEL))
    chips(p, x + 16, y + 46, GROUPS, group, group if group_focus else None)
    for i, (name, detail, size) in enumerate(IN_GROUP):
        ry, on = y + 88 + i * 88, i == focus and not group_focus
        if on:
            p.rect(x + 8, ry, CARD_W - 16, 80, 22, rgba(FIRE))
        a, b = (rgba(INK), rgba(INK)) if on else (rgba(CREAM), rgba(SAND))
        p.icon("play" if on else "check" if i == 0 else "play", x + 44, ry + 40, 30, a if on or i == 0 else rgba(CREAM, 0.0))
        p.text(name, x + 80, ry + 27, 28, a)
        p.text(detail, x + 80, ry + 57, 24, b, False)
        p.text(size, R - 32, ry + 27 if i == 0 else ry + 40, 26, a, True, 2)
        if i == 0:
            p.text("Best match", R - 32, ry + 57, 24, b, False, 2)


def film_sources(p):
    film(p, None)
    source_sheet(p, 1)


def show(p):
    v2.series_base(p, v2.BAD, note="6 of 13 watched")
    names = v2.BAD["seasons"][3]
    for slot in range(-1, 6):
        n = 6 + slot
        v2.tile(p, L + slot * v2.TILE_STEP, v2.TILE_Y, n, names[n - 1], v2.still(v2.BAD["id"], 3, n), "focus" if n == 7 else "rest", n < 7, 0.52 if n == 7 else 0)
    v2.episode_words(p, "One Minute", "May 3, 2010  ·  49m", v2.BAD["one_minute"])
    v2.actions(p, None, v2.RESUME, saved=True, resume=True)
    v2.bad_chip(p)
    more_below(p)


# ---- Search -----------------------------------------------------------------------------------------

KEYS = [*"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"]


def keyboard(p, query, focus):
    x, y, w, h = L, 140, CARD_W, 892
    glass(p, x, y, w, h, 28, FIRE, tinted=False)
    p.rect(x + 28, y + 24, w - 56, 84, 22, rgba(GROUND, 0.55))
    if query:
        tw = p.text(query, x + 56, y + 66, 42, rgba(CREAM))
        p.rect(x + 62 + tw, y + 44, 3, 44, 1.5, rgba(CREAM))
    else:
        p.text("Title, actor or director", x + 56, y + 66, 34, rgba(SAND), False)
    kx, ky = x + 30, y + 132
    for i, s in enumerate(KEYS):
        cx, cy = kx + i % 6 * 112, ky + i // 6 * 104
        on = s == focus
        p.rect(cx, cy, 100, 92, 22, rgba(FIRE) if on else rgba(RIM, 0.10))
        p.text(s, cx + 50, cy + 46, 36, rgba(INK if on else CREAM), True, 1)
    for i, s in enumerate(("Space", "Delete", "Clear")):
        on = s == focus
        p.rect(kx + i * 224, ky + 624, 212, 92, 22, rgba(FIRE) if on else rgba(RIM, 0.10))
        p.text(s, kx + i * 224 + 106, ky + 670, 28, rgba(INK if on else CREAM), True, 1)


def search(p, query="bla", focus="D"):
    stage(p, BLADE["id"], BROWSE_RAMP, 0)
    p.rect(0, 0, 720, 372, 0, rgba(GROUND, 0.9))
    p.grad4(720, 0, 1000, 372, rgba(GROUND, 0.9), rgba(GROUND, 0), rgba(GROUND, 0.9), rgba(GROUND, 0))
    top_bar(p, 4)
    keyboard(p, query, focus)
    x = L + 3 * COL
    header(p, BLADE, x, width=R - x)
    p.text("8 results", x, CHIPS_Y, 26, rgba(SAND), False)
    grid(p, FOUND, 0, x, 4, chosen=True)


def search_start(p):
    """Before a letter is typed: what you looked for last, then what is popular."""
    canvas(p)
    top_bar(p, 4)
    keyboard(p, "", "A")
    x = L + 3 * COL
    p.text("Search again", x, 166, 28, rgba(SAND))
    cx = x
    for s in ("villeneuve", "severance", "black mirror"):
        w = text_w(s, 26) + 48
        p.rect(cx, 194, w, 52, 26, rgba(RIM, 0.12))
        p.text(s, cx + 24, 220, 26, rgba(CREAM))
        cx += w + 12
    p.text("Popular now", x, 306, 28, rgba(SAND))
    grid(p, [*FIRST[1:5], *SHOWS[2:6]], None, x, 4)


# ---- Settings ---------------------------------------------------------------------------------------

SECTIONS = ("Playback", "Screen", "Privacy", "Account", "About")


def settings_frame(p, active, height, focused=None):
    canvas(p)
    top_bar(p, 5)
    glass(p, L, 140, 468, 32 + 80 * len(SECTIONS), 28, FIRE, tinted=False)
    for i, s in enumerate(SECTIONS):
        y, on = 160 + i * 80, i == focused
        if on or i == active:
            p.rect(L + 20, y, 428, 72, 22, rgba(FIRE) if on else rgba(RIM, 0.17))
        p.text(s, L + 52, y + 36, 30, rgba(INK if on else CREAM if i == active else SAND))
    glass(p, 600, 140, 1224, height, 28, FIRE, tinted=False)


def switch(p, x, y, on):
    p.rect(x - 76, y - 21, 76, 42, 21, rgba(CREAM, 0.92 if on else 0.20))
    p.disc(x - 21 if on else x - 55, y, 30, rgba(INK if on else CREAM))


def option(p, y, name, detail, value=None, focused=False):
    x, w = 632, 1160
    p.rect(x, y, w, 104, 22, rgba(RIM, 0.15 if focused else 0.07))
    if focused:
        ring(p, x, y, w, 104, 22)
    p.text(name, x + 32, y + 36, 30, rgba(CREAM))
    p.text(detail, x + 32, y + 73, 26, rgba(SAND), False)
    if isinstance(value, bool):
        p.text("On" if value else "Off", x + w - 124, y + 52, 26, rgba(CREAM if value else SAND), True, 2)
        switch(p, x + w - 32, y + 52, value)
    elif value:
        p.text(value, x + w - 32, y + 52, 28, rgba(CREAM), True, 2)


def settings(p):
    settings_frame(p, 0, 472)
    p.text("Playback", 632, 190, 38, rgba(CREAM))
    option(p, 236, "Skip buttons", "Offer to skip intros, recaps and credits.", True, True)
    option(p, 356, "Play the next episode", "Start it by itself when an episode ends.", True)
    option(p, 476, "Subtitles", "Turn these on when a title has them.", "Off")


def account(p):
    settings_frame(p, 3, 712)
    p.text("Connect TorBox", 632, 190, 38, rgba(CREAM))
    p.text("On your phone or computer, open", 632, 256, 28, rgba(SAND), False)
    p.text("torbox.app/oauth/device", 632, 306, 40, rgba(CREAM))
    p.text("and enter this code", 632, 366, 28, rgba(SAND), False)
    for i, ch in enumerate("481205"):
        p.rect(632 + i * 116, 408, 100, 132, 22, rgba(RIM, 0.10))
        p.text(ch, 682 + i * 116, 474, 72, rgba(CREAM), True, 1)
    v4.dots(p, 648, 600)
    p.text("Waiting for you to enter it. This page updates by itself.", 682, 600, 28, rgba(SAND), False)
    button(p, 632, 660, "Cancel", True)
    p.text("This lets you play the files in your TorBox account.", 632, 790, 26, rgba(SAND), False)


# ---- player -----------------------------------------------------------------------------------------


def player(scene, *draws, gain=1.0):
    def paint(p):
        p.px[:] = np.dstack([scene(), np.ones((H, W), np.float32)])
        q = v4.Bare(gain, p.with_text)
        for draw in draws:
            draw(q)
        p.px = q.px + p.px * (1 - q.px[..., 3:])
        p.runs += q.runs

    return paint


def now_title(p):
    """New: while paused, what this is. The only addition to v4."""
    w = 24 + text_w("Breaking Bad", 28) + 16 + text_w("S3 E7  ·  One Minute", 24, False) + 24
    v4.smoke(p, L, 880, w, 48)
    x = L + 24 + p.text("Breaking Bad", L + 24, 904, 28, rgba(CREAM)) + 16
    p.text("S3 E7  ·  One Minute", x, 904, 24, rgba(SAND), False)


def harbour():
    return kit.scene_harbour()


def tracks(p):
    v4.options(p, "Subtitles", values=("English 5.1", "English", "Off"))
    v4.picker(p, v4.SUBS, 1, 3, more=True)


# ---- splash -----------------------------------------------------------------------------------------

LAMP = (1202, 392, 50)
RINGS = [(150, (0.478, 0.200, 0.251)), (290, (0.345, 0.149, 0.204)), (480, (0.227, 0.102, 0.161))]


@lru_cache(maxsize=1)
def word():
    im = Image.open(ROOT / "pkg" / "splash-kit.png").convert("RGBA").crop((0, 252, W, 502))
    px = np.asarray(im, np.float32) / 255
    return np.dstack([px[..., :3] * px[..., 3:], px[..., 3]])


def splash(p, open_=1.0, lamp=1.0, word_a=1.0):
    """The leap and the word as they are. The light opens on black: no hills, no pines."""
    p.rect(0, 0, W, H, 0, rgba(GROUND))
    for r, tone in reversed(RINGS):
        r = lerp(50, r, open_)
        p.rect(LAMP[0] - r, LAMP[1] - r, 2 * r, 2 * r, r, rgba(tone, 0.55 * word_a))
    p.tex(word(), 0, 460, alpha=word_a)
    if lamp:
        p.disc(LAMP[0], LAMP[1], 100, rgba(FIRE, lamp))


# ---- states -----------------------------------------------------------------------------------------


def message(p, x, y, head, words, action, icon=None):
    if icon:
        p.icon(icon, x + 18, y, 36, rgba(CREAM))
    p.text(head, x + (56 if icon else 0), y, 40, rgba(CREAM))
    p.text(words, x, y + 56, 28, rgba(SAND), False)
    if action:
        button(p, x, y + 104, action, True)


def loading(p):
    canvas(p)
    top_bar(p, 1)
    p.text("Movies", L, NAME_Y, 50, rgba(CREAM))
    v4.dots(p, L + 16, FACTS_Y)
    p.text("Loading movies", L + 46, FACTS_Y, 28, rgba(SAND), False)
    chips(p, L, CHIPS_Y, MOVIE_CHIPS, 0)
    for i in range(14):
        p.rect(L + i % 7 * COL, ROW1 + i // 7 * 360, PW, PH, 22, rgba(RIM, 0.07))


def library_empty(p):
    canvas(p)
    top_bar(p, 3)
    message(p, L, NAME_Y + 4, "Nothing saved yet", "Choose Add to Library on any title and it stays here.", "")
    p.text("Popular right now", L, 306, 32, rgba(CREAM))
    grid(p, FILMS, 0)


def offline(p):
    canvas(p)
    top_bar(p, 0)
    message(p, L, 420, "No internet", "Your library still opens. Playing needs a connection.", "Try again", "alert")


def no_match(p):
    canvas(p)
    top_bar(p, 4)
    keyboard(p, "blaqk", "Delete")
    message(p, L + 3 * COL, NAME_Y + 4, "Nothing called \"blaqk\"", "Check the spelling, or delete a letter.", "")


# ---- sheets -----------------------------------------------------------------------------------------


def shrink(p, w, h):
    im = Image.fromarray((np.clip(p.px[..., :3], 0, 1) * 255 + 0.5).astype(np.uint8))
    return np.asarray(im.resize((w, h), Image.LANCZOS), np.float32) / 255


def shot(draw, w=896, h=504):
    p = Page()
    draw(p)
    return shrink(p, w, h)


def quad(p, cells):
    p.rect(0, 0, W, H, 0, rgba((0.03, 0.026, 0.028)))
    for i, (label, draw) in enumerate(cells):
        x, y = 48 + i % 2 * 928, 32 + i // 2 * 528
        p.tex(shot(draw, 864, 486), x, y + 34, 12)
        p.text(label, x, y + 14, 24, rgba(CREAM))


def states(p):
    quad(p, (("Loading: the layout is already in place", loading), ("Empty Library: something to do, not a blank page", library_empty),
             ("Offline with nothing stored: one button", offline), ("No match: the keyboard keeps the remote", no_match)))


def marked(draw, boxes):
    def paint(p):
        draw(p)
        p.rect(0, 0, W, H, 0, (0, 0, 0, 0.80))
        for i in range(7):
            p.rect(L + i * COL, 0, PW, H, 0, rgba(CREAM, 0.05))
        for label, x, y, w, h in boxes:
            p.rect(x, y, w, h, 16, rgba(FIRE, 0.10))
            p.ring(x, y, w, h, 16, 4, rgba(FIRE))
            p.text(label, x + 20, y + 32, 44, rgba(CREAM)) if h < 90 else p.text(label, x + 24, y + 48, 48, rgba(CREAM))
    return paint


def system(p):
    quad(p, (
        ("Home", marked(home, (("Open slot, 3 columns", L, SHELF_Y, 720, 324), ("Resting, 1 column each", 852, SHELF_Y, 972, 324), ("Next shelf", L, 936, 1728, 144)))),
        ("Movies, Series, Library", marked(movies, (("Name, facts, filters", L, 140, 1728, 188), ("Row 1", L, ROW1, 1728, 324), ("Row 2", L, ROW2, 1728, 324)))),
        ("Detail", marked(film_sources, (("Words", L, 420, 972, 500), ("Pane, 3 columns", 1104, 660, 720, 276), ("Actions", L, 952, 1728, 68)))),
        ("Search", marked(search, (("Keys, 3 columns", L, 140, 720, 892), ("Name, facts", 852, 140, 972, 188), ("Results, 4 columns", 852, ROW1, 972, 684)))),
    ))


RECIPES = (
    ("First run", "No history, nothing saved", (), (
        ("Popular movies", TOP_FILMS), ("Popular series", TOP_SHOWS), ("New movies", NEW_FILMS),
        ("Family films for the holidays", FAMILY), ("Highly rated movies", RATED_FILMS))),
    ("A few evenings in", "Two started, Arrival finished", (ARRIVAL,), (
        ("Keep watching", [MINUTE, DUNE]), ("Popular movies", TOP_FILMS), ("More from Denis Villeneuve", VILLENEUVE),
        ("Popular series", TOP_SHOWS), ("New movies", NEW_FILMS), ("Family films for the holidays", FAMILY))),
    ("Mostly films", "Rich history, 40 saved", (), (
        ("Keep watching", KEEP[1:6]), ("From your library", UNSEEN), ("Popular movies", TOP_FILMS),
        ("More from Denis Villeneuve", VILLENEUVE), ("Popular series", TOP_SHOWS), ("More science fiction", SCIFI))),
    ("Mostly series", "Rich history, 12 saved", (), (
        ("Keep watching", [WOE, MINUTE, BEAR | {"part": 0.8}, ANDOR, SHOGUN]), ("From your library", UNSEEN), ("Popular series", TOP_SHOWS),
        ("More crime series", CRIME), ("Popular movies", TOP_FILMS), ("New series", NEW_SHOWS))),
)
CLAIMS = ("Keep", "From", "More", "Family", "")


def deal(done, rows):
    """A title is shown once. Shelves with few candidates choose first, whatever their place on the page."""
    used, out = {t["id"] for t in done}, {}
    for claim in CLAIMS:
        for label, titles in rows:
            if label in out or not label.startswith(claim):
                continue
            out[label] = [t for t in titles if t["id"] not in used][:6]
            used |= {t["id"] for t in out[label]}
            assert label == "Keep watching" or len(out[label]) == 6, (label, len(out[label]))
    return [(label, out[label]) for label, _ in rows]


def recipes(p):
    """Every shelf of four Homes, top to bottom."""
    p.rect(0, 0, W, H, 0, rgba((0.03, 0.026, 0.028)))
    for c, (name, words, done, rows) in enumerate(RECIPES):
        x = 48 + c * 464
        p.text(name, x, 42, 32, rgba(CREAM))
        p.text(words, x, 80, 24, rgba(SAND), False)
        for r, (label, titles) in enumerate(deal(done, rows)):
            y = 126 + r * 158
            p.text(label, x, y, 24, rgba(CREAM))
            for i, t in enumerate(titles):
                q = Page()
                poster(q, 0, 0, t, True)
                im = Image.fromarray((np.clip(q.px[:PH, :PW], 0, 1) * 255 + 0.5).astype(np.uint8))
                p.tex(np.asarray(im.resize((70, 105), Image.LANCZOS), np.float32) / 255, x + i * 74, y + 20)


# ---- motion: each frame is a real screen at a moment --------------------------------------------------


def flight(p, a, b, t, ra=36, rb=34):
    """The lamp: one shape that leaves as a ring and arrives as a fill."""
    k = out_cubic(t)
    box = [lerp(m, n, k) for m, n in zip(a, b)]
    fill = min(max((k - 0.45) / 0.45, 0), 1)
    rad = lerp(ra, rb, k)
    p.rect(*box, rad, rgba(FIRE, fill))
    p.ring(*box, rad, 5, rgba(FIRE))


def lean(ms):
    """Home to Detail. The picture stays, the old words are cut, the new ones rise, the lamp flies."""
    def paint(p):
        if ms == 0:
            home(p)
            return
        t = ms / 240
        k = out_cubic(ms / 200)
        ramp = [(y0, lerp(a0, a1, k)) for (y0, a0), (_, a1) in zip(HOME_RAMP, ((0, 0.0), (0, 0.06), (0, 0.16), (0, 0.32), (0, 0.44)))]
        stage(p, DUNE["id"], v2.FILM_RAMP if k > 0.5 else ramp[:-1] + [(720, 1.0)], 1360 if k > 0.5 else 0)
        top_bar(p, 0)
        q = Page()
        q.stage = q.bar = False
        film(q, "play" if ms >= 240 else None)
        p.lay(q, 28 * (1 - k) * 0.4, 0.12 + 0.88 * k)
        if ms < 240:
            flight(p, (L - 8, SHELF_Y - 8, 736, 340), (L, v2.ROW_Y, v2.pill_w("Resume", "1h 12m left"), 68), t)
    return paint


def glide(ms):
    def paint(p):
        movies(p, lamp=False, focus=2 if ms else 1, picture=INTER["id"])
        ring(p, L + lerp(1, 2, out_cubic(ms / 160)) * COL, ROW1, PW, PH, 22)
    return paint


def step(ms):
    return lambda p: home(p, 2 if ms else 1, 0 if not ms else 1 - out_cubic(ms / 160), picture=DUNE["id"])


def develop(ms):
    def paint(p):
        if ms <= 300:
            home(p, 2, picture=DUNE["id"])
        elif ms <= 470:
            home(p, 2, picture=DUNE["id"], alpha=1 - out_cubic((ms - 300) / 170))
        else:
            home(p, 2, alpha=out_cubic((ms - 470) / 300))
    return paint


def arrive(ms):
    """A shelf that was a skeleton fills in where it stands. Nothing above it moves."""
    def paint(p):
        home(p, below=("Popular movies", None))
        if ms:
            q = Page()
            q.stage = q.bar = False
            for i, t in enumerate(FIRST):
                poster(q, L + i * COL, NEXT_Y, t)
            p.lay(q, 0, out_cubic(ms / 160))
    return paint


def sheet_in(ms):
    def paint(p):
        film(p, "play" if not ms else None)
        if ms:
            q = Page()
            source_sheet(q)
            k = out_cubic(ms / 120)
            p.lay(q, 16 * (1 - k), k)
    return paint


def bar_glide(ms):
    def paint(p):
        a, b = pill_boxes()[1:3]
        k = out_cubic(ms / 160)
        browse(p, 1, FILMS[4], MOVIE_CHIPS, FILMS, 4, bar=2 if ms else 1)
        p.px[:120] = 0
        q = Page()
        stage(q, FILMS[4]["id"], BROWSE_RAMP)
        top_bar(q, 1, 2 if ms else 1, (lerp(a[0], b[0], k), lerp(a[1], b[1], k)))
        p.px[:120] = q.px[:120]
    return paint


def prompt(ms):
    def paint(p):
        q = Page()
        player(harbour)(q)
        r = v4.Bare(1.0, True)
        r.a = min(ms / 120, 1)
        if ms < 1000:
            skip.pill(r, "Skip intro", True)
        else:
            r.a = 1
            v4.chip(r, 63, 115)
        p.px = r.px + q.px * (1 - r.px[..., 3:])
    return paint


def launch(ms):
    def paint(p):
        if ms <= 0:
            splash(p)
        elif ms < 160:
            k = out_cubic(ms / 160)
            splash(p, 1 - k, 0, 1 - k)
        else:
            q = Page()
            home(q, lamp=FIRE if ms >= 360 else None)
            p.rect(0, 0, W, H, 0, rgba(GROUND))
            p.lay(q, 0, out_cubic((ms - 160) / 300))
        if 0 < ms < 360:
            k = out_cubic(ms / 360)
            box = [lerp(m, n, k) for m, n in zip((1152, 342, 100, 100), (L - 8, SHELF_Y - 8, 736, 340))]
            drained = min(max((ms - 60) / 140, 0), 1)
            p.rect(*box, lerp(50, 36, k), rgba(FIRE, 1 - drained))
            p.ring(*box, lerp(50, 36, k), 5, rgba(FIRE))
    return paint


ROWS = (
    ("Launch", "The lamp leaves the word and becomes the focus ring", launch, (0, 90, 220, 460)),
    ("Open a title", "The picture stays. Only the words change, and the lamp flies to Resume", lean, (0, 60, 140, 240)),
    ("Move along a shelf", "The lamp stays still and the row passes under it", step, (0, 40, 90, 160)),
    ("Move in a grid", "The row stays still and the lamp moves", glide, (0, 30, 70, 160)),
    ("A shelf arrives", "It fills its own skeleton. Your own shelves were there from the first frame", arrive, (0, 40, 90, 160)),
    ("Backdrop", "Waits 300 ms for the remote to rest, dims, then develops", develop, (0, 380, 560, 770)),
    ("Top bar", "The same lamp, as a pill", bar_glide, (0, 30, 70, 160)),
    ("Sources", "16 px up and in. It closes in one frame", sheet_in, (0, 30, 70, 120)),
    ("Skip intro", "A fade only. Nothing slides over a film", prompt, (0, 60, 120, 1000)),
)


def storyboard():
    cw, ch, top, pitch = 440, 248, 130, 340
    px = np.zeros((top + pitch * len(ROWS) + 20, W, 4), np.float32)
    px[..., :3], px[..., 3] = (0.03, 0.026, 0.028), 1

    def write(s, x, y, size, col, bold=True):
        p = Page()
        w = p.text(s, x, 60, size, rgba(col), bold)
        band = p.px[20:100]
        y = int(y) - 40
        px[y : y + 80] = band + px[y : y + 80] * (1 - band[..., 3:])
        return w

    write("One lamp moves. The room does not.", 48, 62, 44, CREAM)
    for r, (name, words, make, times) in enumerate(ROWS):
        y = top + r * pitch
        w = write(name, 48, y + 18, 30, FIRE)
        write(words, 48 + w + 20, y + 18, 26, SAND, False)
        for i, ms in enumerate(times):
            x = 48 + i * (cw + 21)
            px[y + 44 : y + 44 + ch, x : x + cw, :3] = shot(make(ms), cw, ch)
            label = "OK" if (name, ms) == ("Skip intro", 1000) else f"{ms} ms"
            write(label, x, y + 44 + ch + 20, 24, CREAM)
    return px


# ---- output -----------------------------------------------------------------------------------------

SCREENS = {
    "01-home": home,
    "02-home-first-run": home_first,
    "03-home-new-episode": home_new_episode,
    "04-home-top-bar": lambda p: home(p, lamp=CREAM, bar=1),
    "05-movies": movies,
    "06-movies-filters": lambda p: browse(p, 1, FILMS[0], MOVIE_CHIPS, FILMS, 0, chip=8),
    "07-series": series,
    "08-library": library,
    "09-search-start": search_start,
    "10-search": search,
    "11-detail-film": film,
    "12-detail-film-sources": film_sources,
    "13-detail-film-unavailable": film_unavailable,
    "14-detail-series": show,
    "15-after-film": after_film,
    "16-settings": settings,
    "17-settings-sign-in": account,
    "18-player-paused": player(harbour, lambda q: v4.episode(q, paused=True), now_title),
    "19-player-tracks": player(harbour, tracks),
    "20-player-skip-intro": player(lambda: skip.picture("harbour"), lambda q: skip.pill(q, "Skip intro", True)),
    "21-player-next-episode": player(lambda: skip.picture("credits"), lambda q: skip.card(q, "S3 E8", "I See You", secs=8)),
    "22-splash": splash,
    "23-states": states,
    "24-system": system,
    "25-home-recipes": recipes,
}
SHEETS = ("23-states", "24-system", "25-home-recipes")
ON_ART = ("01", "02", "03", "04", "05", "06", "07", "08", "10", "11", "12", "13", "14", "15")


def save(name):
    if name == "26-motion":
        px = storyboard()
    else:
        p = Page()
        SCREENS[name](p)
        px = p.px
    Image.fromarray((np.clip(px[..., :3], 0, 1) * 255 + 0.5).astype(np.uint8)).save(OUT / f"{name}.png", optimize=True)
    print(f"{name}.png")


# ---- checks -----------------------------------------------------------------------------------------


def old_home(p):
    """lamplight.rs draw_backdrop, top_bar and draw_page as they are, for the fill comparison."""
    p.rect(0, 0, W, H, 0, (0.06, 0.04, 0.06, 1), rgba(GROUND))
    p.tex(v2.picture(DUNE["id"])[43:667], 0, 0)
    p.rect(0, 490, W, 134, 0, rgba(GROUND, 0), rgba(GROUND))
    v1.glass(p, 96, 36, 1728, 76, 38, FIRE)
    p.rect(90, 668, 732, 334, 32, rgba(FIRE, 0.1))
    v1.glass(p, 96, 672, 720, 324, 28, FIRE)
    p.tex(v2.poster(DUNE["id"]), 96, 672, 28)
    p.ring(96, 672, 720, 324, 28, 4, rgba(FIRE))
    for i in range(5):
        p.tex(rest(FILMS[i]["id"]), 852 + i * COL, 672, 24)


def old_movies(p):
    """draw_catalog as it is: every resting poster is drawn graded, then again at full brightness."""
    p.rect(0, 0, W, H, 0, (0.06, 0.04, 0.06, 1), rgba(GROUND))
    v1.glass(p, 96, 36, 1728, 76, 38, FIRE)
    for i, t in enumerate(FILMS[:13]):
        for _ in range(2):
            p.tex(v2.poster(t["id"]), L + i % 7 * COL, 256 + i // 7 * 394, 22)


def bounds(name, p):
    small = sorted({(size, s) for s, size, *_ in p.runs if size < 24 and s})
    # Text in a sliver past the margin is cut on purpose; text that straddles the margin is a mistake.
    cut = [s for s, _, _, (x0, _, x1, y1), *_ in p.runs if s and (x0 < L - 1 < x1 or x0 < R + 1 < x1 or y1 > 1052)]
    boxes = [(s, b) for s, _, _, b, *_ in p.runs if s.strip()]
    hit = [(a, b) for i, (a, x) in enumerate(boxes) for b, y in boxes[i + 1 :] if a != b
           and min(x[2], y[2]) - max(x[0], y[0]) > 2 and min(x[3], y[3]) - max(x[1], y[1]) > 2]
    print(f"  {name:26}", f"TOO SMALL {small}" if small else "", f"OUTSIDE {cut}" if cut else "", f"OVERLAP {hit}" if hit else "", "" if small or cut or hit else "ok")


def contrast(name, white):
    """Every string against the least helpful 3% of the pixels behind it."""
    p = Page(with_text=False)
    p.white = white
    SCREENS[name](p)
    worst = []
    for s, size, _, (x0, y0, x1, y1), col, a in p.runs:
        patch = p.px[max(0, int(y0)) : int(y1) + 1, max(0, int(x0)) : int(x1) + 1, :3].reshape(-1, 3)
        if not len(patch) or not s.strip() or x1 <= 0:
            continue
        order = np.argsort(kit.luminance(patch))
        n = max(1, len(order) * 3 // 100)
        for back in (patch[order[-n]], patch[order[n - 1]]):
            ink = np.array(col[:3]) * col[3] * a + back * (1 - col[3] * a)
            hi, lo = sorted((float(kit.luminance(ink)), float(kit.luminance(back))), reverse=True)
            worst.append(((hi + 0.05) / (lo + 0.05), s[:26], size))
    return "   ".join(f"{r:4.1f} {s!r} {size}" for r, s, size in sorted(set(worst))[:2])


NAMES = """The Godfather;Heat;Alien;Whiplash;Dune Part Two;Grand Budapest Hotel;Inception;Parasite;Interstellar;Arrival;Her;Fargo;Severance;
Breaking Bad;The Bear;Andor;Shogun;Black Mirror;Dark;Chernobyl;The Wire;Better Call Saul;The Last of Us;The Sopranos;Peaky Blinders;Rick and Morty;
Spirited Away;Mad Max Fury Road;Blade Runner 2049;Dr Strangelove;Die Hard;Home Alone;Love Actually;Harry Potter;Game of Thrones;Emily in Paris""".replace("\n", "").upper().split(";")


def presses():
    """Arrow and OK presses to type the first five characters, always from A. Shortest path, no wrap."""
    def old(c):
        return {(3, 6), (3, 7)} if c == " " else {divmod(KEYS.index(c), 10)}

    def new(c):
        return {(6, 0), (6, 1)} if c == " " else {divmod(KEYS.index(c), 6)}

    for label, place in (("now, 10 across", old), ("new, 6 across", new)):
        total = 0
        for name in NAMES:
            at = (0, 0)
            for ch in name[:5]:
                best = min(place(ch), key=lambda q: abs(q[0] - at[0]) + abs(q[1] - at[1]))
                total += abs(best[0] - at[0]) + abs(best[1] - at[1]) + 1
                at = best
        print(f"  {label:18} {total / len(NAMES):.1f} presses")


def checks():
    print("\ntext size, margins, overlap")
    plain = [n for n in SCREENS if n not in SHEETS]
    for n in plain:
        p = Page()
        SCREENS[n](p)
        bounds(n, p)
    print("\nlowest contrast, with this artwork, then with a white picture")
    for n in plain:
        print(f"  {n:26}{contrast(n, False)}")
        if n[:2] in ON_ART:
            print(f"  {'':26}{contrast(n, True)}")
    print("\nfilled, in millions of pixels")
    for label, draw in (("Home now", old_home), ("Home new", home), ("Movies now", old_movies), ("Movies new", movies), ("Search new", search),
                        ("Film new", film), ("Film, sources open", film_sources), ("Series new", show), ("After a film", after_film), ("Settings new", settings)):
        p = Page()
        draw(p)
        print(f"  {label:20} {p.filled / 1e6:.2f}")
    print("\nto type the first five characters of a title")
    presses()


if __name__ == "__main__":
    want = [a for a in sys.argv[1:] if not a.startswith("--")]
    if "--check" not in sys.argv:
        for screen in (*SCREENS, "26-motion"):
            if not want or any(w in screen for w in want):
                save(screen)
    if not want:
        checks()
