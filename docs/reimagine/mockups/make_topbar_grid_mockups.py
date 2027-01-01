"""Renders docs/reimagine/mockups/topbar-grid-*.png, the mockups for docs/reimagine/TOPBAR-GRID-REDESIGN.md.

    python docs/reimagine/mockups/make_topbar_grid_mockups.py            # every mockup, then the checks
    python docs/reimagine/mockups/make_topbar_grid_mockups.py scroll     # only names containing "scroll"
    python docs/reimagine/mockups/make_topbar_grid_mockups.py --check    # only the checks

Same rules as make_reimagine_mockups.py, which it imports and does not change: Pillow and numpy, no network, and only
shapes the real Painter has.
"""

import sys
from functools import lru_cache

import numpy as np
from PIL import Image

sys.dont_write_bytecode = True
import make_reimagine_mockups as r  # noqa: E402
from make_controls_mockups import CREAM, FIRE, H, INK, RIM, SAND, W, rgba, text_w  # noqa: E402
from make_reimagine_mockups import GROUND, L, PH, PW, R, Page, lerp, out_cubic, v2  # noqa: E402

SHEET = (0.03, 0.026, 0.028)

# ---- tokens (TOPBAR-GRID-REDESIGN.md) ---------------------------------------------------------------

LINE_C, WORD_PX, PAD, GAP, PILL_H = 72, 28, 22, 4, 52
WASH = 0.16
SCRIM_FLAT, SCRIM_END, SCRIM_MAX, SCRIM_KEEP = 104, 200, 0.70, 0.29
CLOCK_PX, CELL, COLON = 28, 18, 10
TITLE_Y, FACTS_Y, CHIPS_Y, CHIP_H = 146, 198, 262, 48
ROW_Y, PITCH, CLIP_Y, EDGE_H = 312, 360, 294, 18
RAMP = [(30, 0.0), (110, 0.24), (200, 0.60), (262, 0.90), (294, 1.0)]
RING_OUT, RING_TIGHT, RING_W = 8, 3, 5


def spring(ms, k, zeta):
    """The closed form nuvio_ui::Spring uses, from rest: 0 at the start, 1 at the target."""
    w = k**0.5
    d, t = w * (1 - zeta * zeta) ** 0.5, ms / 1000
    return float(1 - np.exp(-zeta * w * t) * (np.cos(d * t) + zeta * w / d * np.sin(d * t)))


def grid_spring(ms):
    return spring(ms, 1300.0, 0.96)


def pill_spring(ms):
    return spring(ms, 1500.0, 0.92)


def mix(a, b, t):
    return tuple(lerp(x, y, t) for x, y in zip(a, b))


# ---- the line ---------------------------------------------------------------------------------------


def slots():
    """(pill x, pill w) for each word. The first word's ink starts on the page margin."""
    x, out = L - PAD, []
    for s in r.WORDS:
        w = text_w(s, WORD_PX) + 2 * PAD
        out.append((x, w))
        x += w + GAP
    return out


def need(p):
    """How dark the top must be for this picture. In the app: one number, found on the worker that decodes it."""
    band = np.concatenate([p.px[36:108, 60:1000, :3].reshape(-1, 3), p.px[36:108, 1700:1840, :3].reshape(-1, 3)])
    peak = float(np.percentile(band @ np.array((0.30, 0.59, 0.11)), 98))
    return min(max(1 - SCRIM_KEEP / max(peak, 1e-3), 0.0), SCRIM_MAX)


def scrim(p):
    a = need(p)
    if a > 0.01:
        p.rect(0, 0, W, SCRIM_FLAT, 0, rgba(GROUND, a))
        p.rect(0, SCRIM_FLAT, W, SCRIM_END - SCRIM_FLAT, 0, rgba(GROUND, a), rgba(GROUND, 0))


def clock_w(s):
    return sum(COLON if c == ":" else CELL for c in s)


def clock(p, s="9:07"):
    x = R - clock_w(s)
    for c in s:
        cell = COLON if c == ":" else CELL
        p.text(c, x + cell / 2, LINE_C, CLOCK_PX, rgba(SAND), True, 1, note=s)
        x += cell


def chevron(p, x, alpha=1.0):
    p.mask(v2.icon_mask("chevron", 22), x, LINE_C - 11, rgba(SAND, 0.8 * alpha))


def line(p, active, focused=None, at=None, heat=1.0, time="9:07", word_x=None, others=1.0, folding=None):
    """Six words and the time. No pane. `folding` 0..1 carries the chosen word from its slot to the margin."""
    if not p.bar:
        return
    scrim(p)
    clock(p, time)
    box = slots()
    name_w = text_w(r.WORDS[active], WORD_PX)
    if folding is not None:
        x = lerp(box[active][0], L - PAD, folding)
        if heat > 0.01:
            p.rect(x, LINE_C - PILL_H / 2, box[active][1], PILL_H, PILL_H / 2, rgba(FIRE, heat))
        p.text(r.WORDS[active], x + PAD, LINE_C, WORD_PX, rgba(INK if heat > 0.5 else CREAM))
        chevron(p, x + PAD + name_w + 10, max(0.0, 1 - 2 * heat))
        return
    if focused is None and active != 0:
        p.text(r.WORDS[active], L, LINE_C, WORD_PX, rgba(CREAM))
        chevron(p, L + name_w + 10)
        return
    at = (at or box[focused]) if focused is not None else None
    if focused != active:
        p.rect(box[active][0], LINE_C - PILL_H / 2, box[active][1], PILL_H, PILL_H / 2, rgba(RIM, WASH * others))
    if at:
        p.rect(at[0], LINE_C - PILL_H / 2, at[1], PILL_H, PILL_H / 2, rgba(FIRE, heat))
    for i, (s, (x, w)) in enumerate(zip(r.WORDS, box)):
        x = word_x + PAD if i == active and word_x is not None else x + PAD
        ink = w - 2 * PAD
        rest = rgba(CREAM if i == active else SAND, 1.0 if i == active else others)
        over_ = (min(x + ink, at[0] + at[1]) - max(x, at[0])) / ink if at and heat > 0.5 else 0.0
        under = word_x is not None and i != active  # while the line opens, the pill hides the words it passes
        if over_ <= 0 or over_ >= 1:
            if over_ <= 0 or not under:
                p.text(s, x, LINE_C, WORD_PX, rgba(INK) if over_ >= 1 else rest)
        else:
            split_word(p, s, x, at, rest, ((rest, False),) if under else ((INK, True), (rest, False)))


def split_word(p, s, x, at, rest, parts):
    """Painter::clip twice: dark where the pill is, pale where it is not. No letter is ever dark on dark."""
    a, b = round(at[0]), round(at[0] + at[1])
    for col, inside in parts:
        q = Page()
        q.text(s, x, LINE_C, WORD_PX, rgba(col) if inside else col)
        if inside:
            q.px[:, :a] = q.px[:, b:] = 0
        else:
            q.px[:, a:b] = 0
        p.lay(q)
        p.runs += q.runs


def top_bar(p, active, focused=None, at=None):
    line(p, SECTION.get("now", active), focused, at)


SECTION = {}
r.top_bar = v2.top_bar = top_bar

# ---- grid -------------------------------------------------------------------------------------------

CHIPS = {1: r.MOVIE_CHIPS, 2: ("Popular", "New", "Highly rated", "Action", "Comedy", "Crime", "Drama", "Mystery", "Sci-Fi"), 3: r.LIBRARY_CHIPS}
MORE = r.ids("0111161", "0120737", "0060196", "0075148", "0059742", "1205489", "0068646", "0099785", "0241527", "0088763", "0133093", "3397884", "1160419", "2316411")
FILMS = [t for t in r.FILMS if not t.get("bare")] + r.ids("6262770") + MORE
SHOWS = [{k: v for k, v in t.items() if k != "seen"} for t in r.SHOWS] + r.ids("4406178", "0944947", "13016388", "11691774", "31938062", "16358384", "4687880")
FILMS[18] = r.title("0133093", "The Matrix", "1999  ·  2h 16m  ·  Action, Sci-Fi", "8.7")
FILMS[11] = FILMS[11] | {"name": "Inception", "facts": "2010  ·  2h 28m  ·  Action, Adventure", "rating": "8.8"}


def chip_boxes(labels):
    x, out = L, []
    for s in labels:
        w = text_w(s, 26) + 44
        out.append((x, w))
        x += w + 8
    return out


def chips(p, labels, active, focused=None):
    for i, (s, (x, w)) in enumerate(zip(labels, chip_boxes(labels))):
        if i in (active, focused):
            p.rect(x, CHIPS_Y - CHIP_H / 2, w, CHIP_H, CHIP_H / 2, rgba(FIRE) if i == focused else rgba(RIM, WASH))
        p.text(s, x + 22, CHIPS_Y, 26, rgba(INK if i == focused else CREAM if i == active else SAND))


def ring(p, x, y, col=FIRE, out=RING_OUT):
    p.ring(x - out, y - out, PW + 2 * out, PH + 2 * out, 22 + out, RING_W, rgba(col))


def cell(i, top=0):
    return L + i % 7 * 252, ROW_Y + (i // 7 - top) * PITCH


def poster(p, x, y, t, lit=0.0):
    """`lit` 0 is the rest grade, 1 is full colour. Both draws are needed only while the light changes hands."""
    if t.get("blank"):
        p.rect(x, y, PW, PH, 22, rgba(RIM, 0.10 if lit else 0.07))
    elif t.get("bare") or t.get("part") or t.get("new") or t.get("seen"):
        r.poster(p, x, y, t, lit > 0.5)
    else:
        if lit < 1:
            p.tex(r.rest(t["id"]), x, y, 22)
        if lit > 0:
            p.tex(v2.poster(t["id"]), x, y, 22, alpha=lit)


def grid(p, titles, lit, top=0, scroll=0.0, lamp=None, out=RING_OUT, col=FIRE):
    """Two rows and the head of a third. `lamp` is placed without `scroll`: rows pass under the ring."""
    q = Page()
    for i, t in enumerate(titles):
        x, y = cell(i, top)
        y = round(y + scroll)
        if y < H and y + PH > CLIP_Y and (scroll or i // 7 >= top):
            poster(q, x, y, t, lit.get(i, 0.0))
    q.px[:CLIP_Y] = 0
    p.lay(q)
    p.filled += q.filled
    p.runs += q.runs
    if scroll:
        p.rect(0, CLIP_Y, W, EDGE_H, 0, rgba(GROUND), rgba(GROUND, 0))
    if lamp is not None:
        ring(p, *cell(lamp, top), col, out)


def caption(p, t, extra="", alpha=1.0):
    a, p.a = p.a, p.a * alpha
    p.text(r.fit(t["name"], 50, True, 1200), L, TITLE_Y, 50, rgba(CREAM))
    r.facts(p, t, L, FACTS_Y, extra)
    p.a = a


def page(p, section, titles, focus, top=0, extra="", picture=None, alpha=1.0, words_a=1.0, chip=None, on=0, nav=None,
         scroll=0.0, lit=None, lamp=-1, out=RING_OUT, col=None):
    """Movies, Series and Library. `nav` is the line's arguments when the remote is on it."""
    t = titles[focus]
    if p.stage:
        r.stage(p, picture or t["id"], RAMP, alpha=alpha)
    line(p, section, **(nav or {}))
    caption(p, t, extra, words_a)
    chips(p, CHIPS[section], on, chip)
    col = col or (CREAM if nav or chip is not None else FIRE)
    grid(p, titles, {focus: 1.0} if lit is None else lit, top, scroll, focus if lamp == -1 else lamp, out, col)


def movies(p, focus=4, **kw):
    page(p, 1, FILMS, focus, **kw)


def series(p, focus=1, **kw):
    page(p, 2, SHOWS, focus, **kw)


def library(p):
    page(p, 3, r.SAVED + r.ids("0111161", "0120737", "0060196", "0075148", "0059742", "1205489", "0068646", "0099785"), 0)


def scrolled(p, ms=45):
    """Down from row 2 to row 3. The ring has not moved; the rows are on their way under it."""
    movies(p, focus=18, top=1, picture=r.BLADE49["id"], scroll=PITCH * (1 - grid_spring(ms)),
           lit={11: max(0.0, 1 - ms / 160), 18: min(1.0, ms / 120)})


# ---- the other three directions -----------------------------------------------------------------------


def old_glass(p, x, w):
    """top_bar_with_pill's pane as it is in lamplight.rs."""
    p.rect(x + 2, 50, w - 4, 68, 34, (0.01, 0.004, 0.012, 0.30), (0.01, 0.004, 0.012, 0.42))
    p.rect(x, 40, w, 68, 34, rgba((0.20, 0.12, 0.18), 0.56), rgba((0.10, 0.06, 0.11), 0.68), rim=rgba(RIM, 0.42), rim_top=1.4, rim_w=1.6)


def bare_movies(p, x=0):
    p.bar = False
    movies(p)
    p.bar = True


def option_bar(p):
    bare_movies(p)
    boxes = r.pill_boxes()
    old_glass(p, boxes[0][0] - 28, 886)
    old_glass(p, 1708, 116)
    p.rect(boxes[1][0], 54, boxes[1][1], 40, 20, rgba(FIRE))
    for i, (s, (x, _)) in enumerate(zip(r.WORDS, boxes)):
        p.text(s, x + 24, 74, 26, rgba(INK if i == 1 else SAND))
    p.text("9:07", 1766, 74, 26, rgba(CREAM), True, 1)


def option_rail(p):
    bare_movies(p)
    clock(p)
    p.rect(0, 0, 360, H, 0, rgba((0.11, 0.065, 0.12), 0.94))
    p.grad4(360, 0, 120, H, rgba(GROUND, 0.7), rgba(GROUND, 0), rgba(GROUND, 0.7), rgba(GROUND, 0))
    for i, s in enumerate(r.WORDS):
        y = 300 + i * 88
        if i == 1:
            p.rect(40, y - 34, 288, 68, 34, rgba(FIRE))
        p.text(s, 84, y, 32, rgba(INK if i == 1 else SAND))


def option_doors(p):
    bare_movies(p)
    p.rect(0, 0, W, H, 0, rgba(GROUND, 0.86))
    clock(p)
    words = ("2 to finish", "Popular, New, Highly rated", "1 new episode", "13 saved", "Title, actor or director", "Playback, Privacy, Account")
    for i, (s, w) in enumerate(zip(r.WORDS, words)):
        x, y = L + i % 3 * 588, 372 + i // 3 * 300
        p.rect(x, y, 552, 264, 28, rgba(RIM, 0.10))
        if i == 1:
            p.ring(x - 8, y - 8, 568, 280, 36, 5, rgba(FIRE))
        p.text(s, x + 40, y + 176, 50, rgba(CREAM))
        p.text(w, x + 40, y + 224, 26, rgba(SAND), False)


def open_line(p):
    movies(p, nav={"focused": 1})


def presses(row=3):
    """Average presses from a film in the grid to each of the five other pages. Row counts from 0."""
    others = (0, 2, 3, 4, 5)
    today = [1 if t == 0 else min(row + 2 + abs(t - 1) + 1, 2 + t + 1) for t in others]
    back_opens = [2 if t == 0 else 1 + abs(t - 1) + 1 for t in others]
    doors = [2 if t == 0 else 1 + abs(t % 3 - 1) + t // 3 + 1 for t in others]
    return {k: sum(v) / 5 for k, v in (("bar", today), ("line", back_opens), ("rail", back_opens), ("doors", doors))}


def options(p):
    sheet(p, "Four ways to move between pages", "Each one shown while the remote is on it, from the same film")
    n = presses()
    cells = (
        ("Today: a glass bar", "Always there, across the middle of the picture", option_bar, n["bar"], "4.0 if Back opened it too"),
        ("A side rail", "Familiar, but covers the first column and Home's row", option_rail, n["rail"], "Hides posters"),
        ("Six doors", "Fewest presses, but the page you were on is gone", option_doors, n["doors"], "Hides the page"),
        ("Recommended: one line of words", "Folds to the page's name. Nothing is ever covered", open_line, n["line"], "Hides nothing"),
    )
    for i, (name, words_, draw, count, hides) in enumerate(cells):
        x, y = 48 + i % 2 * 928, 92 + i // 2 * 496
        best = i == 3
        p.text(name, x, y + 14, 28, rgba(FIRE if best else CREAM))
        p.text(words_, x, y + 48, 24, rgba(SAND), False)
        p.tex(r.shot(draw, 712, 400), x, y + 72, 12)
        p.text(f"{count:.1f}", x + 732, y + 112, 56, rgba(CREAM))
        for k, s in enumerate(("presses to", "change page,", "from row 4")):
            p.text(s, x + 732, y + 162 + k * 30, 24, rgba(SAND), False)
        for k, s in enumerate(r.wrap(hides, 26, 150, 3, True)):
            p.text(s, x + 732, y + 290 + k * 34, 26, rgba(CREAM))


# ---- sheets -----------------------------------------------------------------------------------------

FRAMES = {}


@lru_cache(maxsize=None)
def rendered(key):
    p = Page()
    FRAMES[key](p)
    return np.clip(p.px[..., :3], 0, 1)


def frame(name, draw):
    FRAMES[name] = draw
    return name


def crop(p, key, box, x, y, w=None, rad=12):
    """A piece of a real frame, at 1:1 unless `w` asks for another width."""
    x0, y0, x1, y1 = box
    px = rendered(key)[y0:y1, x0:x1]
    if w and w != x1 - x0:
        h = round((y1 - y0) * w / (x1 - x0))
        im = Image.fromarray((px * 255 + 0.5).astype(np.uint8)).resize((w, h), Image.LANCZOS)
        px = np.asarray(im, np.float32) / 255
    p.tex(px, x, y, rad)


def sheet(p, title, words_):
    p.rect(0, 0, W, H, 0, rgba(SHEET))
    w = p.text(title, 48, 46, 38, rgba(CREAM))
    p.text(words_, 48 + w + 24, 48, 26, rgba(SAND), False)


def note(p, s, x, y, col=SAND, bold=False, align=0, size=24):
    p.text(s, x, y, size, rgba(col), bold, align)


def over(art, *args, **kw):
    def draw(p):
        if art == "white":
            p.white = True
        r.stage(p, r.BLADE49["id"] if art == "browse" else r.INTER["id"], RAMP if art == "browse" else r.HOME_RAMP, 1360 if art == "browse" else 0)
        line(p, *args, **kw)
    return draw


def glide(a, b, ms):
    k = pill_spring(ms)
    return tuple(lerp(m, n, k) for m, n in zip(slots()[a], slots()[b]))


def dim_h(p, x0, x1, y, s):
    p.rect(x0, y - 1, x1 - x0, 2, 0, rgba(CREAM, 0.8))
    for x in (x0, x1):
        p.rect(x - 1, y - 8, 2, 16, 0, rgba(CREAM, 0.8))
    p.text(s, (x0 + x1) / 2, y + 26, 24, rgba(CREAM), False, 1)


def dim_v(p, x, y0, y1, s, side=1):
    p.rect(x - 1, y0, 2, y1 - y0, 0, rgba(CREAM, 0.8))
    for y in (y0, y1):
        p.rect(x - 8, y - 1, 16, 2, 0, rgba(CREAM, 0.8))
    p.text(s, x + 16 * side, (y0 + y1) / 2, 24, rgba(CREAM), False, 0 if side > 0 else 2)


def line_states(p):
    sheet(p, "The line", "Words on the picture, and the time. No panes")
    rows = (
        ("At rest on a page", "Its name, and a mark that there is more", over("browse", 1)),
        ("Opened", "Back from any row, or Up from the top", over("browse", 1, 1)),
        ("Moving, 40 ms", "Letters turn dark where the pill covers them", over("browse", 1, 2, glide(1, 2, 40))),
        ("At rest on Home", "All six words, always", over("home", 0, None, time="12:58")),
        ("On plain white", "The top darkens only as far as this picture needs", over("white", 0, None, time="12:58")),
    )
    for i, (name, words_, draw) in enumerate(rows):
        y = 92 + i * 108
        key = frame(f"line-{i}", draw)
        crop(p, key, (60, 26, 1100, 122), 48, y)
        crop(p, key, (1680, 26, 1860, 122), 1104, y)
        note(p, name, 1316, y + 26, CREAM, True, size=28)
        for k, s in enumerate(r.wrap(words_, 24, 540, 2)):
            note(p, s, 1316, y + 62 + k * 30)
    # 3x measurements
    s, ox, oy, x0, y0 = 3, 130, 700, 64, 38
    crop(p, "line-1", (x0, y0, x0 + 300, y0 + 68), ox, oy, 300 * s)
    box = slots()

    def px(x):
        return ox + (x - x0) * s

    dim_v(p, ox - 22, oy + (46 - y0) * s, oy + (98 - y0) * s, "52", side=-1)
    base = oy + 68 * s + 22
    dim_h(p, px(box[0][0]), px(L), base, "22")
    dim_h(p, px(box[0][0]), px(sum(box[0])), base + 56, "word + 44")
    dim_h(p, px(sum(box[0])), px(box[1][0]), base, "4")
    note(p, "Words 28 bold, centred on y 72. The ink starts on the margin, x 96", ox, oy - 26)
    for i, t in enumerate(("10:08", "11:11")):
        k = frame(f"clock-{t}", over("browse", 1, None, time=t))
        cx = 1120 + i * 380
        crop(p, k, (1724, y0, 1840, y0 + 68), cx, oy, 348)
        x = R - clock_w(t)
        for c in t:
            w = COLON if c == ":" else CELL
            p.ring(cx + (x - 1724) * 3, oy + (57 - y0) * 3, w * 3, 90, 1, 1.5, rgba(CREAM, 0.35))
            x += w
    note(p, "Time 28 bold, ends on x 1824. Digits in 18 px cells, colon 10", 1120, oy - 26)
    note(p, "A new minute changes digits and moves nothing", 1120, base + 4, CREAM)


def focus_sheet(p):
    sheet(p, "Poster states", "Nothing grows and nothing moves its neighbours. Light and ring do the work")
    cells = (
        ("Resting", "Rest grade. No rim", {}, None, FIRE, RING_OUT),
        ("Focused", "Full colour, Fire ring", {3: 1.0}, 3, FIRE, RING_OUT),
        ("Landing, 40 ms", "Ring opens from 3 to 8 px", {3: 0.33}, 3, FIRE, lerp(RING_TIGHT, RING_OUT, out_cubic(40 / 140))),
        ("Kept", "Remote is on the line or filters", {3: 1.0}, 3, CREAM, RING_OUT),
    )
    for i, (name, words_, lit, lamp, col, out) in enumerate(cells):
        def draw(q, lit=lit, lamp=lamp, col=col, out=out):
            r.stage(q, r.BLADE49["id"], RAMP)
            grid(q, FILMS, lit, lamp=lamp, out=out, col=col)
        x = 48 + i * 464
        crop(p, frame(f"cell-{i}", draw), (832, 296, 1088, 652), x, 96, 432)
        note(p, name, x, 726, CREAM, True, size=28)
        note(p, words_, x, 762)
    special = [*FILMS[:7]]
    special[1] = {"blank": True}
    special[2] = special[3] = r.title("0", "The Body in the Snow", "", bare=True)

    def odd(q):
        r.stage(q, r.BLADE49["id"], RAMP)
        grid(q, special, {3: 1.0}, lamp=3)
    for i, (x0, name, words_) in enumerate(((332, "On its way", "A flat tile. No icon, no shimmer"), (584, "No poster exists", "Its name, 28 bold"),
                                            (836, "No poster, focused", "Brighter tile, Fire ring"))):
        x = 48 + i * 620
        crop(p, frame("odd", odd), (x0, 304, x0 + 248, 464), x, 812, 330)
        note(p, name, x + 346, 850, CREAM, True, size=26)
        for k, row in enumerate(r.wrap(words_, 24, 250, 3)):
            note(p, row, x + 346, 888 + k * 32)


def heading(p, name, words_):
    p.text(name, L, TITLE_Y, 50, rgba(CREAM))
    p.text(words_, L, FACTS_Y, 28, rgba(SAND), False)


def loading(p):
    r.stage(p, r.BLADE49["id"], RAMP)
    line(p, 1)
    heading(p, "Sci-Fi", "Loading movies")
    chips(p, CHIPS[1], 8)
    grid(p, [{"blank": True}] * 21, {0: 1.0}, lamp=0)


def empty(p):
    r.canvas(p, GROUND)
    line(p, 1)
    heading(p, "Nothing here right now", "Choose another filter.")
    chips(p, CHIPS[1], 7, 7)


def within(section, draw):
    def paint(p):
        SECTION["now"] = section
        draw(p)
        SECTION.clear()
    return paint


def every_page(p):
    sheet(p, "The same line on every page", "The player has none")
    cells = (("Detail: still inside Movies", "Back returns to the poster you came from", within(1, r.film)),
             ("Library: the same grid", "Back opens the line, as on Movies", library),
             ("Search", "Back opens the line; the letters stay typed", r.search),
             ("Settings", "Back opens the line", r.settings),
             ("Loading a filter", "The ring waits on the first tile", loading),
             ("An empty filter", "The remote stays on the filters", empty))
    for i, (name, words_, draw) in enumerate(cells):
        x, y = 48 + i % 3 * 616, 108 + i // 3 * 484
        p.text(name, x, y + 12, 28, rgba(CREAM))
        p.text(words_, x, y + 48, 24, rgba(SAND), False)
        p.tex(r.shot(draw, 592, 333), x, y + 80, 12)


# ---- motion: each frame is a real screen at a moment --------------------------------------------------


def unfold(ms):
    """Back, from a film. The name goes to its place in the line; the others fade in around it."""
    if ms == 0:
        return movies
    k, box = pill_spring(ms), slots()
    x = lerp(L - PAD, box[1][0], k)
    return lambda p: movies(p, nav={"focused": 1, "at": (x, box[1][1]), "word_x": x, "heat": out_cubic(ms / 90), "others": min(max((ms - 30) / 120, 0), 1)})


def along(ms):
    return lambda p: movies(p, nav={"focused": 2 if ms else 1, "at": glide(1, 2, ms)})


def become(ms):
    """OK on Series. The word you chose becomes the page's name."""
    def draw(p):
        if ms == 0:
            movies(p, nav={"focused": 2})
            return
        q = Page()
        q.bar = False
        k = out_cubic(ms / 200)
        series(q, focus=0, out=lerp(RING_TIGHT, RING_OUT, out_cubic(ms / 140)))
        p.rect(0, 0, W, H, 0, rgba(GROUND))
        p.lay(q, round(11 * (1 - k)), 0.12 + 0.88 * k)
        line(p, 2, folding=pill_spring(ms), heat=max(0.0, 1 - ms / 120))
    return draw


def light(ms):
    """Right, from Interstellar to Blade Runner."""
    if ms == 0:
        return lambda p: movies(p, focus=1)
    return lambda p: movies(p, focus=2, picture=r.INTER["id"], words_a=0.3 + 0.7 * min(ms / 120, 1), lit={1: max(0.0, 1 - ms / 160), 2: min(1.0, ms / 120)},
                            out=lerp(RING_TIGHT, RING_OUT, out_cubic(ms / 140)))


def scroll(ms):
    if ms == 0:
        return lambda p: movies(p, focus=11, picture=r.BLADE49["id"])
    return lambda p: scrolled(p, ms) if ms < 200 else movies(p, focus=18, top=1, picture=r.BLADE49["id"])


def follow(ms):
    """ms since the remote came to rest. Picture out 200, in 300, as on Home."""
    def smooth(t):
        t = min(max(t, 0), 1)
        return t * t * (3 - 2 * t)

    old = ms < 850
    a = 1 - smooth((ms - 650) / 200) if old else smooth((ms - 850) / 300)
    return lambda p: movies(p, picture=r.INTER["id"] if old else None, alpha=a)


ROWS = (
    ("Open the line", "Back: the name takes its place among the others", unfold, (0, 40, 90, 200), (40, 20, 1000, 300), "next frame"),
    ("Along it", "The pill glides and never overshoots a word", along, (0, 30, 70, 200), (40, 20, 1000, 124), "next frame"),
    ("Open a page", "The word you chose becomes the page's name", become, (0, 40, 90, 200), (40, 20, 1000, 480), "80 ms fade"),
    ("Poster to poster", "One dims, one develops, the ring opens 5 px", light, (0, 40, 90, 160), (334, 290, 830, 654), "next frame"),
    ("Scroll a row", "The ring stays and the rows pass under it", scroll, (0, 45, 90, 250), (580, 226, 1620, 1080), "next frame"),
    ("The picture follows", "After 650 ms of rest. Skimming never changes it", follow, (600, 750, 1000, 1150), (0, 0, W, 560), "80 ms fade"),
)


def storyboard():
    cw, gap, y = 352, 16, 110
    heights = [round(cw * (b[3] - b[1]) / (b[2] - b[0])) for *_, b, _ in ROWS]
    px = np.zeros((y + sum(heights) + len(ROWS) * 112, W, 4), np.float32)
    px[..., :3], px[..., 3] = SHEET, 1

    def write(s, x, cy, size, col, bold=True):
        p = Page()
        w = p.text(s, x, 60, size, rgba(col), bold)
        band = p.px[20:100]
        top = int(cy) - 40
        px[top : top + 80] = band + px[top : top + 80] * (1 - band[..., 3:])
        return w

    write("Nothing moves unless the remote moved it", 48, 52, 38, CREAM)
    for (name, words_, make, times, box, reduced), h in zip(ROWS, heights):
        w = write(name, 48, y + 14, 30, FIRE)
        write(words_, 48 + w + 20, y + 14, 26, SAND, False)
        for i, ms in enumerate((*times, None)):
            x = 48 + i * (cw + gap)
            part = Page()
            crop(part, frame(f"{name}-{ms or times[-1] if ms is None else ms}", make(times[-1] if ms is None else ms)), box, 0, 0, cw, 10)
            part = part.px[:h, :cw]
            px[y + 42 : y + 42 + h, x : x + cw] = part + px[y + 42 : y + 42 + h, x : x + cw] * (1 - part[..., 3:])
            write(f"Reduced: {reduced}" if ms is None else f"{ms} ms", x, y + 42 + h + 20, 24, SAND if ms is None else CREAM)
        y += h + 112
    return px


# ---- output -----------------------------------------------------------------------------------------

SCREENS = {
    "topbar-grid-01-options": options,
    "topbar-grid-02-home": lambda p: r.home(p),
    "topbar-grid-03-movies": movies,
    "topbar-grid-04-movies-line-open": open_line,
    "topbar-grid-05-series-filters": lambda p: series(p, chip=5, extra="Next: S2 E4"),
    "topbar-grid-06-movies-scroll": scrolled,
    "topbar-grid-07-line": line_states,
    "topbar-grid-08-poster-states": focus_sheet,
    "topbar-grid-09-every-page": every_page,
}
FULL = ("02", "03", "04", "05", "06")


def save(name):
    if name.endswith("motion"):
        px = storyboard()
    else:
        p = Page()
        SCREENS[name](p)
        px = p.px
    Image.fromarray((np.clip(px[..., :3], 0, 1) * 255 + 0.5).astype(np.uint8)).save(r.OUT / f"{name}.png", optimize=True)
    print(f"{name}.png", px.shape[1], "x", px.shape[0])


def today(p):
    """draw_catalog as it is: canvas, bar quad, and a full-quad hairline ring on every resting poster."""
    p.rect(0, 0, W, H, 0, (0.160, 0.101, 0.085, 1), rgba(GROUND))
    p.rect(0, 32, W, 88, 0, rgba(GROUND, 0.01))
    r.header(p, r.DUNE)
    for i, t in enumerate(FILMS[:14]):
        poster(p, L + i % 7 * 252, 348 + i // 7 * 360, t, float(i == 0))
    p.filled += 14 * PW * PH


def plain(p):
    """If the TV cannot afford the picture, or the title has none."""
    r.canvas(p, GROUND)
    p.stage = False
    movies(p, focus=11)


def checks():
    r.SCREENS.update(SCREENS)
    print("\ntext size, margins, overlap")
    for n in SCREENS:
        if n[12:14] in FULL:
            p = Page()
            SCREENS[n](p)
            # The clock is one string drawn digit by digit; count it once.
            p.runs = [q for i, q in enumerate(p.runs) if i == 0 or q[0] != p.runs[i - 1][0]]
            r.bounds(n, p)
    print("\nlowest contrast, with this artwork, then with a white picture")
    for n in SCREENS:
        if n[12:14] in FULL:
            print(f"  {n:34}{r.contrast(n, False)}\n  {'':34}{r.contrast(n, True)}")
    print("\nfilled, in millions of pixels")
    for label, draw in (("Movies today", today), ("Movies, at rest", movies), ("Movies, no picture", plain), ("Movies, line open", open_line),
                        ("Movies, scrolling", scrolled), ("Poster to poster, 40 ms", light(40)), ("Six doors", option_doors)):
        p = Page()
        draw(p)
        print(f"  {label:26} {p.filled / 1e6:.2f}")
    for label, kw in (("line at rest", {}), ("line open", {"focused": 1})):
        p = Page()
        line(p, 1, **kw)
        print(f"  {label:26} {p.filled / 1e3:.0f} thousand")
    print("\nscrim", {k: round(s, 2) for k, s in ((t["name"], scrim_for(t)) for t in (r.BLADE49, r.INTER, r.DUNE, r.BAD, r.SEVERANCE, r.ARRIVAL))}, "white", round(scrim_for(None), 2))
    for row in (0, 3, 9):
        print("presses from row", row + 1, {k: round(v, 1) for k, v in presses(row).items()})
    print("slots", [(round(a), round(b)) for a, b in slots()])
    for k, labels in CHIPS.items():
        print(r.WORDS[k], [(round(a), round(b)) for a, b in chip_boxes(labels)])
    times = (16, 33, 50, 66, 83, 100, 133, 166, 200)
    print("GRID, px left of 360:", {ms: round(360 * (1 - grid_spring(ms)), 1) for ms in times})
    print("PILL, part left:", {ms: round(1 - pill_spring(ms), 3) for ms in times})


def scrim_for(t):
    p = Page()
    p.white = t is None
    r.stage(p, (t or r.DUNE)["id"], r.HOME_RAMP, 0)
    return need(p)


if __name__ == "__main__":
    want = [a for a in sys.argv[1:] if not a.startswith("--")]
    if "--check" not in sys.argv:
        for screen in (*SCREENS, "topbar-grid-10-motion"):
            if not want or any(w in screen for w in want):
                save(screen)
    if not want:
        checks()
