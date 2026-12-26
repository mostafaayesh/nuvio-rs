"""Renders docs/mockups/playback-v3-*.png, the mockups for docs/PLAYBACK-CONTROLS-V3.md.

    python docs/mockups/make_playback_v3_mockups.py           # every mockup, then the checks
    python docs/mockups/make_playback_v3_mockups.py stats     # only names containing "stats"
    python docs/mockups/make_playback_v3_mockups.py --check   # only the checks

Needs Pillow, numpy and, the first time, curl. Reuses the Painter stand-in of make_controls_mockups.py and
the artwork cache of make_detail_mockups.py; neither is changed. Backdrops stand in for film frames and
come from metahub.space into a temp folder, never into the repository. Offline, a drawn scene is used.
Titles are real; tracks, sizes, times, hosts and every number in the stats are illustrative.

The checks cover contrast over a full-white frame, text overlap, safe margins, smallest text, and how many
pixels each screen fills next to the v2 overlay. Fill is counted from the shapes. It is not a GPU timing.
"""

import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_controls_mockups as kit  # noqa: E402
import make_detail_mockups as detail  # noqa: E402
from make_controls_mockups import CREAM, FIRE, H, HERE, INK, RIM, SAND, STAR, T0, W, clock, mix, rgba, text_w, time_w  # noqa: E402

# ---- geometry (docs/PLAYBACK-CONTROLS-V3.md section 3) ----------------------------------------------

SHEET = (96, 800, 1728, 232, 32)
STRIP = (96, 940, 1728, 92, 32)
BAR = (96, 36, 1728, 76, 38)
PANEL = (96, 36, 760, 718, 32)
L, R = 136, 1784
HEAD_Y, LINE_Y, KEY_Y, KEY_H = 844, 892, 940, 68
WORDS_X, WORD1_Y, WORD2_Y = 536, 960, 993
STRIP_Y, STRIP_X0, STRIP_X1 = 986, 440, 1540
AUDIO, SUBS, STATS = (1072, 296), (1384, 232), (1632, 152)
PICK_X, PICK_W, PICK_END = 1104, 720, 784
GROOVE = (0.030, 0.016, 0.034)

LENGTH = 2 * 3600 + 46 * 60 + 6
AT = 3600 + 12 * 60 + 40
FILM = dict(id="tt15239678", title="Dune: Part Two", facts="2024  ·  4K  ·  Dolby Vision  ·  Atmos  ·  62.1 GB", ends="Ends 10:40")
SERIES = dict(id="tt0903747", title="One Minute  ·  Breaking Bad", facts="1080p  ·  DD+  ·  3.4 GB", ends="Ends 9:33")
SNOW = dict(id=None, title="The Whiteout", facts="2023  ·  4K  ·  HDR10  ·  DTS-HD  ·  48.6 GB", ends="Ends 10:40")


def average(gb, seconds):
    """human_bytes counts in 1024s, so this does too."""
    return f"{gb * 1024**3 * 8 / seconds / 1e6:.0f} Mb/s average"


# What the bar and the panel say. `says` is the addon's label, `plays` is what the TV reported.
FILM_STATS = dict(
    says=("4K", "Dolby Vision", "Atmos", "62.1 GB", average(62.1, LENGTH)),
    plays=("3840 × 1608", "HDR10", "23.976 fps", "Dolby Digital Plus 5.1"),
    bar=("3840 × 1608", "HDR10, not Dolby Vision", "DD+ 5.1", "42 s ahead", "1"),
    warn=True,
)
SERIES_STATS = dict(bar=("1920 × 1080", "SDR", "DD+ 5.1", "3 min ahead", "0"), warn=False)
SNOW_STATS = dict(
    says=("4K", "HDR10", "DTS-HD", "48.6 GB", average(48.6, LENGTH)),
    plays=("3840 × 2160", "HDR10", "23.976 fps", "DTS 5.1"),
    bar=("3840 × 2160", "HDR10", "DTS 5.1", "42 s ahead", "1"),
    warn=False,
)


# ---- Painter stand-in, with a pixel count -----------------------------------------------------------


@lru_cache(maxsize=None)
def info_mask(px):
    k = px * 8 / 24
    im = Image.new("L", (px * 8, px * 8), 0)
    d = ImageDraw.Draw(im)
    d.ellipse([1.4 * k, 1.4 * k, 22.6 * k, 22.6 * k], fill=255)
    d.ellipse([3.6 * k, 3.6 * k, 20.4 * k, 20.4 * k], fill=0)
    d.rounded_rectangle([10.9 * k, 10.2 * k, 13.1 * k, 17.6 * k], radius=1.1 * k, fill=255)
    d.ellipse([10.7 * k, 6.2 * k, 13.3 * k, 8.8 * k], fill=255)
    return np.asarray(im.resize((px, px), Image.LANCZOS))


class Glass(detail.Sheet):
    def __init__(self, *args, **kw):
        super().__init__(*args, **kw)
        self.filled = 0
        self.booked = np.zeros((H, W), bool)

    def _over(self, at, rgb_premult, alpha):
        self.filled += alpha.size
        if np.any(rgb_premult):  # exact black needs no alpha conversion (straighten.rs)
            self.booked[at] = True
        super()._over(at, rgb_premult, alpha)

    def icon(self, name, cx, cy, px, col):
        m = info_mask(int(px)) if name == "info" else detail.icon_mask(name, int(px))
        self.mask(m, cx - px / 2, cy - px / 2, col)


# ---- film frames ------------------------------------------------------------------------------------


@lru_cache(maxsize=None)
def frame(tid, scope=False):
    im = tid and detail.art(f"https://images.metahub.space/background/large/{tid}/img", f"{tid}-bg")
    if im is None:
        return kit.scene_whiteout() if tid is None else kit.scene_harbour()
    if not scope:
        return detail.as_float(detail.cover(im, W, H))
    out = np.zeros((H, W, 3), np.float32)
    out[138 : H - 138] = detail.as_float(detail.cover(im, W, H - 276))
    return out


def tint_of(tid):
    return detail.tint_of(tid) if tid else kit.extract_accent(kit.scene_whiteout())


# ---- parts ------------------------------------------------------------------------------------------


def pane(p, x, y, w, h, rad, tint):
    """The Detail sheet's colours, denser because there is moving video behind it. One rect and one rim."""
    top = tuple(c * 0.80 + t * 0.124 + 0.03 for c, t in zip((0.22, 0.14, 0.19), tint))
    bot = tuple(c * 0.84 + t * 0.08 for c, t in zip((0.11, 0.065, 0.12), tint))
    k = 0.4 if p.gain < 1 else 1.0
    p.rect(x, y, w, h, rad, rgba(top, 1 - 0.10 * k), rgba(bot, 1 - 0.06 * k), rim=rgba(RIM, 0.12), rim_top=0.30, rim_w=1.4)


def key(p, x, w, state, h=KEY_H, y=KEY_Y, wash=0.10):
    """state: rest, focus, on (Cream outline: this is in use) or off. Returns the ink."""
    if state == "focus":
        p.shadow_outside(x, y, w, h, h / 2, 26, 4, rgba(FIRE, 0.30))
        p.rect(x, y, w, h, h / 2, rgba(FIRE))
        return rgba(INK)
    a = 0.03 if state == "off" else wash
    p.rect(x, y, w, h, h / 2, rgba(RIM, a), rgba(RIM, a * 0.6))
    p.ring(x, y, w, h, h / 2, 3.0 if state == "on" else 1.4, rgba(CREAM, 1.0 if state == "on" else 0.13))
    return rgba(CREAM, 0.36 if state == "off" else 1.0)


def labelled(p, x, w, state, icon, label, wash=0.10, size=26):
    ink = key(p, x, w, state, wash=wash)
    label = detail.fit(label, size, True, w - 82)
    x0 = x + (w - 44 - text_w(label, size)) / 2
    cy = KEY_Y + KEY_H / 2
    p.icon(icon, x0 + 16, cy, 34, ink)
    p.text(label, x0 + 44, cy, size, ink)


def groove(p, x0, x1, y, at, buffered=None, target=None, focused=False, sweep=None, lit=1.0):
    """The line. Fractions of the length. Returns the x of the playhead or target."""
    h = 20 if focused or target is not None else 10
    w, t = x1 - x0, y - h / 2
    p.rect(x0, t, w, h, h / 2, rgba(GROOVE, 0.80), rim=rgba(RIM, 0.22), rim_w=1.4)
    px = x0 + w * at
    if buffered:
        p.rect(x0, t, w * buffered, h, h / 2, rgba(CREAM, 0.30))
    if sweep is not None:
        cx = round(px + (x1 - px) * sweep)
        p.grad_h(max(px, cx - 140), t + 1, min(140, cx - px), h - 2, rgba(CREAM, 0), rgba(CREAM, 0.66))
        p.grad_h(cx, t + 1, min(140, x1 - h / 2 - cx), h - 2, rgba(CREAM, 0.66), rgba(CREAM, 0))
    kit.lit(p, x0, px, t, h)
    if target is not None:
        tx = x0 + w * target
        col = rgba(FIRE, 0.62) if tx > px else rgba(mix(T0, FIRE, 0.34), 0.90)
        p.rect(min(px, tx), t, abs(tx - px), h, 0, col)
        p.rect(px - 6, y - 19, 12, 38, 6, rgba(T0, 0.92))
        p.rect(px - 3, y - 16, 6, 32, 3, rgba(CREAM))
        kit.lamp(p, tx, lit, y)
        return tx
    if focused:
        kit.lamp(p, px, lit, y)
    else:
        kit.bead(p, px, y)
    return px


def tape(p, y, at, focused=False):
    """No length: minute ticks run under a mark that stops in the middle."""
    x, h = min(L + at, 960), 20 if focused else 10
    p.rect(L, y - h / 2, R - L, h, h / 2, rgba(GROOVE, 0.80), rim=rgba(RIM, 0.22), rim_w=1.4)
    kit.lit(p, L, x, y - h / 2, h)
    for m in range(max(0, int(at // 60) - 14), int(at // 60) + 15):
        tx = x + m * 60 - at
        if L + 12 < tx < R - 12 and abs(tx - x) > 30:
            big = m % 5 == 0
            p.rect(tx - 1.5, y - (h / 2 if big else h / 4), 3, h if big else h / 2, 1, rgba(INK, 0.6) if tx < x and tx > 420 else rgba(CREAM, 0.5))
    (kit.lamp if focused else kit.bead)(p, x, *((1.0, y) if focused else (y,)))


def head(p, about):
    x = L + p.text(detail.fit(about["title"], 34, True, 760), L, HEAD_Y, 34, rgba(CREAM)) + 26
    w = p.text(about["ends"], R, HEAD_Y, 26, rgba(CREAM), True, 2) + 24 if about["ends"] else 0
    w += p.text("9:07", R - w, HEAD_Y, 26, rgba(SAND), False, 2)
    p.text(detail.fit(about["facts"], 26, False, R - w - 40 - x), x, HEAD_Y, 26, rgba(SAND), False)


def words(p, one, two, icon=None, x=WORDS_X):
    if icon:
        p.icon(icon, x + 15, WORD1_Y, 30, rgba(STAR if icon == "alert" else CREAM))
    tx = x + (42 if icon else 0)
    for part in one:
        tx += p.time(part, tx, WORD1_Y, 28, rgba(CREAM)) if part[:1].isdigit() else p.text(part, tx, WORD1_Y, 28, rgba(CREAM))
    p.text(two, x, WORD2_Y, 26, rgba(SAND), False)


def keys(p, focus, paused=False, stats=False, audio="English 5.1", subs="Off", opened=None, off=()):
    state = lambda name: "off" if name in off else "focus" if name == focus else "on" if name == opened else "rest"  # noqa: E731
    labelled(p, L, 200, state("play"), "play" if paused else "pause", "Play" if paused else "Pause", 0.16, 30)
    for name, x in (("back", 352), ("forward", 436)):
        ink = key(p, x, 68, state(name))
        p.icon("skip-" + name, x + 34, KEY_Y + 33, 56, ink)
        p.text("10" if name == "back" else "30", x + 34, KEY_Y + 36, 24, ink, True, 1)
    labelled(p, *AUDIO, state("audio"), "audio", audio)
    labelled(p, *SUBS, state("subs"), "cc", subs)
    labelled(p, *STATS, "on" if stats and focus != "stats" else state("stats"), "info", "Stats")


def full(about, focus="play", paused=False, at=AT, length=LENGTH, buffered=0.455, one=None, two=None, icon=None, sweep=None, **kw):
    def draw(p, tint):
        pane(p, *SHEET, tint)
        head(p, about)
        if length:
            groove(p, L, R, LINE_Y, at / length, buffered, focused=focus == "line", sweep=sweep)
            left = f"{clock(length - at)} left"
        else:
            tape(p, LINE_Y, at, focus == "line")
            left = "Length not known"
        words(p, one or (["Paused at ", clock(at)] if paused else [clock(at)]), two or left, icon)
        keys(p, focus, paused, **kw)

    return draw


# ---- stats ------------------------------------------------------------------------------------------


def stats_bar(stats):
    def draw(p, tint):
        pane(p, *BAR, tint)
        for x, label, value in zip((136, 452, 948, 1240, R), ("Picture", "Colour", "Sound", "Buffer", "Waits"), stats["bar"]):
            if x == R:
                x -= text_w(label, 24, False) + 12 + text_w(value, 26)
            x += p.text(label, x, 75, 24, rgba(SAND), False) + 12
            if label == "Colour" and stats["warn"]:
                p.icon("alert", x + 14, 74, 28, rgba(STAR))
                x += 36
            p.text(value, x, 75, 26, rgba(CREAM))

    return draw


AHEAD = [38, 41, 44, 46, 45, 47, 49, 50, 48, 50, 51, 49, 44, 36, 27, 18, 9, 2, 0, 6, 14, 21, 27, 31, 34, 33, 36, 38, 37, 39, 41, 40, 43, 44, 42, 41, 43, 44, 43, 42]


def stats_panel(p, tint, stats):
    x, y, w, h, rad = PANEL
    res, colour, sound, size, rate = stats["says"]
    picture, shown, fps, heard = stats["plays"]
    pane(p, x, y, w, h, rad, tint)
    c1, c2, c3, end, step, y = x + 32, x + 184, x + 408, x + w - 32, 35, y + 43

    def cell(s, at, width, bold=True, col=CREAM, warn=False):
        if warn:
            p.icon("alert", at + 14, y - 1, 28, rgba(STAR))
            at, width = at + 36, width - 36
        p.text(detail.fit(s, 24, bold, width), at, y, 24, rgba(col), bold)

    p.text("Stats", c1, y, 28, rgba(CREAM))
    cell("Source says", c2, 210, False, SAND)
    cell("TV is playing", c3, end - c3, False, SAND)
    y += step + 3
    for label, says, plays, warn in (
        ("Picture", res, picture, False),
        ("Colour", colour, shown, stats["warn"]),
        ("Frame rate", "–", fps, False),
        ("Sound", sound, heard, False),
        ("Size", size, "", False),
        ("Bitrate", rate, "Not reported", False),
    ):
        cell(label, c1, 148, False, SAND)
        cell(says, c2, 216, True, SAND if says == "–" else CREAM)
        cell(plays, c3, end - c3, True, SAND if plays == "Not reported" else CREAM, warn)
        y += step

    def rule():
        nonlocal y
        p.rect(c1, y - 11, end - c1, 1.5, 0, rgba(RIM, 0.14))
        y += 17

    rule()
    gx, gw, gh, gy = c3, end - c3, 58, y - 13
    p.rect(gx, gy + gh, gw, 2, 0, rgba(RIM, 0.30))
    for i, v in enumerate(AHEAD):
        n = max(3, gh * min(v, 60) / 60)
        p.rect(gx + i * gw / 40, gy + gh - n, gw / 40 - 2, n, 1, rgba(STAR if v < 3 else CREAM, 1.0 if v < 3 else 0.62))
    for label, value in (("Buffer", "42 s ahead"), ("Waits", "1, for 2.3 s")):
        cell(label, c1, 148, False, SAND)
        cell(value, c2, 216)
        y += step
    rule()
    for block in (
        (("State", "Playing"), ("Position", f"{clock(AT)} of {clock(LENGTH)}"), ("Start", "3.2 s"), ("Last jump", "0.8 s")),
        (("Audio", "Track 1 of 4, English"), ("Subtitles", "Off, 5 available")),
        (("Link host", "store-031.weur.tb-cdn.st  ·  MKV"), ("TV", "webOS 9.2.4  ·  Nuvio 0.10.0")),
    ):
        for label, value in block:
            cell(label, c1, 148, False, SAND)
            cell(value, c2, end - c2)
            y += step
        if block[0][0] != "Link host":
            rule()


def stats_full(stats):
    return lambda p, tint: stats_panel(p, tint, stats)


# ---- screens ----------------------------------------------------------------------------------------


def scrub(p, tint):
    to = AT + 18 * 60 + 20
    pane(p, *SHEET, tint)
    tx = groove(p, L, R, LINE_Y, AT / LENGTH, 0.455, to / LENGTH)
    big, small = clock(to), "+18:20"
    w = time_w(big, 42) + 16 + text_w(small, 28)
    x = min(max(tx - w / 2, L), R - w)
    x += p.time(big, x, 840, 42, rgba(CREAM)) + 16
    p.text(small, x, 841, 28, rgba(SAND))
    x = L
    for k, v in (("OK", f"Jump to {clock(to)}"), ("Back", f"Stay at {clock(AT)}")):
        x += p.text(k, x, 974, 28, rgba(CREAM)) + 14
        x += p.text(v, x, 974, 28, rgba(SAND), False) + 64


def strip(one, two, right, **line):
    def draw(p, tint):
        pane(p, *STRIP, tint)
        x = L + (p.time(one, L, STRIP_Y, 32, rgba(CREAM)) if one[0].isdigit() else p.text(one, L, STRIP_Y, 28, rgba(CREAM))) + 16
        p.text(two, x, STRIP_Y, 26, rgba(SAND), False)
        groove(p, STRIP_X0, STRIP_X1, STRIP_Y, AT / LENGTH, **line)
        p.text(right, R, STRIP_Y, 26, rgba(SAND), False, 2)

    return draw


def rest(p, tint):
    s = clock(AT)
    pane(p, 96, 964, 68 + text_w("Paused", 28) + 16 + time_w(s, 28) + 30, 68, 34, tint)
    p.icon("pause", 96 + 38, 998, 32, rgba(CREAM))
    x = 164 + p.text("Paused", 164, 998, 28, rgba(CREAM)) + 16
    p.time(s, x, 998, 28, rgba(SAND))


def picker(title, rows, playing, focus, first=0, total=None):
    def draw(p, tint):
        h = 76 + len(rows) * 76 + 12
        y = PICK_END - h
        pane(p, PICK_X, y, PICK_W, h, 32, tint)
        p.text(title, PICK_X + 32, y + 42, 30, rgba(CREAM))
        p.text(f"{total or len(rows)} tracks", PICK_X + PICK_W - 32, y + 42, 26, rgba(SAND), False, 2)
        for i, (name, note) in enumerate(rows):
            ry, x, w = y + 76 + i * 76, PICK_X + 20, PICK_W - 40
            lit = i == focus
            if lit:
                p.shadow_outside(x, ry, w, 68, 20, 26, 4, rgba(FIRE, 0.28))
                p.rect(x, ry, w, 68, 20, rgba(FIRE))
            else:
                p.rect(x, ry, w, 68, 20, rgba(RIM, 0.075), rgba(RIM, 0.045))
                p.ring(x, ry, w, 68, 20, 3.0 if i == playing else 1.4, rgba(CREAM, 1.0 if i == playing else 0.12))
            if i == playing:
                p.disc(x + 36, ry + 34, 34, rgba(INK if lit else CREAM))
                p.icon("check", x + 36, ry + 34, 24, rgba(CREAM if lit else INK))
            p.text(name, x + 72, ry + (21 if note else 34), 28, rgba(INK if lit else CREAM))
            if note:
                p.text(note, x + 72, ry + 50, 24, rgba(INK if lit else SAND), False)

    return draw


AUDIO_ROWS = [("English", "Dolby Digital Plus 5.1"), ("English", "AAC Stereo"), ("French", "Dolby Digital 5.1"), ("Spanish", "Dolby Digital 5.1")]
SNOW_ROWS = [("English", "DTS 5.1"), *AUDIO_ROWS[1:]]
SUB_ROWS = [("Off", ""), ("English", "SRT"), ("English", "PGS"), ("Arabic", "SRT"), ("French", "SRT"), ("Spanish", "SRT")]


def stopped(p, tint):
    p.rect(0, 0, W, H, 0, (0, 0, 0, 1))
    pane(p, *SHEET, tint)
    p.text("Dune: Part Two", L, HEAD_Y, 34, rgba(CREAM))
    p.icon("alert", L + 16, LINE_Y, 32, rgba(STAR))
    x = L + 46 + p.text("This source stopped playing", L + 46, LINE_Y, 28, rgba(CREAM)) + 24
    p.text("TV error 204", x, LINE_Y, 26, rgba(SAND), False)
    labelled(p, L, 232, "focus", "restart", "Try again", size=30)
    labelled(p, L + 248, 284, "rest", "chevron", "Other sources", size=28)
    words(p, ["Carries on from ", clock(AT)], "Same source, 4K Dolby Vision", x=L + 564)


def both(*parts):
    def draw(p, tint):
        for part in parts:
            part(p, tint)

    return draw


def states(p, _):
    p.rect(0, 0, W, H, 0, rgba((0.075, 0.042, 0.082)), rgba((0.020, 0.011, 0.024)))
    p.text("Playback, every state", L, 76, 44, rgba(CREAM))

    def key_row(y, label, state, paused):
        p.text(label, L, y, 26, rgba(SAND), False)
        ink = key(p, 330, 200, state, y=y - 34, wash=0.16)
        s = "Play" if paused else "Pause"
        x = 330 + (200 - 44 - text_w(s, 30)) / 2
        p.icon(s.lower(), x + 16, y, 34, ink)
        p.text(s, x + 44, y, 30, ink)
        for name, x in (("back", 546), ("forward", 630)):
            ink = key(p, x, 68, state, y=y - 34)
            p.icon("skip-" + name, x + 34, y - 1, 56, ink)
            p.text("10" if name == "back" else "30", x + 34, y + 2, 24, ink, True, 1)

    p.text("Keys", L, 146, 30, rgba(CREAM))
    for i, (label, state, paused) in enumerate((("Resting", "rest", False), ("Remote is here", "focus", True), ("In use", "on", False), ("Unavailable", "off", False))):
        key_row(212 + i * 88, label, state, paused)

    p.text("The line", 800, 146, 30, rgba(CREAM))
    rows = (("Remote elsewhere", {}), ("Remote on the line", dict(focused=True)), ("Moving forward", dict(target=0.62)), ("Moving back", dict(target=0.33)),
            ("Jump sent, waiting", dict(target=0.62, lit=0.35)), ("Loading", dict(sweep=0.5, buffered=0.445)))
    for i, (label, kw) in enumerate(rows):
        y = 206 + i * 58
        p.text(label, 800, y, 26, rgba(SAND), False)
        groove(p, 1080, R, y, 0.44, **{"buffered": 0.52, **kw})

    p.text("What the words say", L, 576, 30, rgba(CREAM))
    said = ((["1:12:40"], "1:33:26 left", None), (["Paused at ", "1:12:40"], "1:33:26 left", None), (["31:20"], "Length not known", None), (["Starting"], "4K Dolby Vision", None),
            (["Loading 40%"], "1:33:26 left", None), (["Couldn't jump"], "Still at 1:12:40", "alert"), (["Couldn't pause"], "Still playing", "alert"), (["Couldn't change audio"], "Still English 5.1", "alert"))
    for i, (one, two, icon) in enumerate(said):
        x, dy = L + (i % 4) * 420, 640 + (i // 4) * 96
        tx = x
        if icon:
            p.icon(icon, x + 15, dy, 30, rgba(STAR))
            tx += 42
        for part in one:
            tx += p.time(part, tx, dy, 28, rgba(CREAM)) if part[0].isdigit() else p.text(part, tx, dy, 28, rgba(CREAM))
        p.text(two, x, dy + 33, 26, rgba(SAND), False)

    p.text("Tint comes from the title's artwork. Focus never does.", L, 848, 30, rgba(CREAM))
    for i, (label, tint) in enumerate((("Dune: Part Two", tint_of("tt15239678")), ("Breaking Bad", tint_of("tt0903747")), ("The Whiteout", tint_of(None)), ("No artwork", FIRE))):
        x = L + i * 420
        pane(p, x, 888, 388, 100, 32, tint)
        key(p, x + 16, 68, "focus", y=904)
        p.icon("pause", x + 50, 938, 34, rgba(INK))
        p.text(label, x + 104, 938, 28, rgba(CREAM))


SCREENS = {
    "paused": ("tt15239678", True, full(FILM, paused=True)),
    "playing": ("tt0903747", False, full(SERIES, at=21 * 60 + 8, length=47 * 60, buffered=0.52, audio="English 5.1", subs="English")),
    "playing-loading": (None, False, full(SNOW, focus="forward", buffered=0.4385, one=["Loading 40%"], two=f"{clock(AT)}  ·  {clock(LENGTH - AT)} left", sweep=0.42)),
    "loading": ("tt15239678", True, strip("Loading", "40%", f"{clock(LENGTH - AT)} left", buffered=0.4385, sweep=0.42)),
    "line-focus": ("tt15239678", True, full(FILM, focus="line")),
    "scrub": ("tt15239678", True, scrub),
    "skip": (None, False, strip(clock(AT + 60), "+1:00", f"{clock(LENGTH - AT - 60)} left", buffered=0.455, target=(AT + 60) / LENGTH)),
    "paused-rest": ("tt15239678", True, rest),
    "unknown-length": ("tt0903747", False, full(dict(SERIES, ends=""), at=31 * 60 + 20, length=None, subs="English")),
    "audio": ("tt15239678", True, both(full(FILM, focus=None, opened="audio"), picker("Audio", AUDIO_ROWS, 0, 2))),
    "subtitles": (None, False, both(full(SNOW, focus=None, opened="subs", subs="English"), picker("Subtitles", SUB_ROWS, 1, 1, total=5))),
    "stats-bar": ("tt15239678", True, stats_bar(FILM_STATS)),
    "stats-bar-controls": ("tt0903747", False, both(stats_bar(SERIES_STATS), full(SERIES, focus="stats", at=21 * 60 + 8, length=47 * 60, buffered=0.52, stats=True))),
    "stats-full": ("tt15239678", True, stats_full(FILM_STATS)),
    "stats-full-everything": (None, False, both(stats_full(SNOW_STATS), full(SNOW, focus=None, opened="audio", stats=True, buffered=(AT + 42) / LENGTH), picker("Audio", SNOW_ROWS, 0, 1))),
    "refused": (None, False, full(SNOW, one=["Couldn't jump"], two=f"Still at {clock(AT)}", icon="alert")),
    "stopped": ("tt15239678", False, stopped),
    "states": (None, False, states),
}


def layer(name, gain=1.0, with_text=True):
    tid, _, draw = SCREENS[name]
    p = Glass(gain, with_text)
    draw(p, tint_of(tid))
    return p


def render(name):
    tid, scope, _ = SCREENS[name]
    p = layer(name)
    out = p.px[..., :3] + frame(tid, scope) * (1 - p.px[..., 3:])
    path = HERE / f"playback-v3-{name}.png"
    Image.fromarray((np.clip(out, 0, 1) * 255 + 0.5).astype(np.uint8)).save(path, optimize=True)
    print(path.name)


# ---- checks -----------------------------------------------------------------------------------------


def worst_contrast(p):
    under, worst = p.px[..., :3] + (1 - p.px[..., 3:]), (99, "")
    for label, size, _, (x0, y0, x1, y1), col, a in p.runs:
        patch = under[max(0, int(y0)) : int(y1) + 1, max(0, int(x0)) : int(x1) + 1].reshape(-1, 3)
        lum = kit.luminance(patch)
        back = patch[np.argsort(lum)[-max(1, len(lum) * 3 // 100)]]
        ink = np.array(col[:3]) * p.gain * col[3] * a + back * (1 - col[3] * a)
        hi, lo = sorted((float(kit.luminance(ink)), float(kit.luminance(back))), reverse=True)
        worst = min(worst, ((hi + 0.05) / (lo + 0.05), label))
    return worst


def layout_faults(p):
    out = []
    for i, (label, size, _, (x0, y0, x1, y1), *_rest) in enumerate(p.runs):
        if size < 24:
            out.append(f"{label!r} is {size}px")
        if x0 < 95 or x1 > 1825 or y0 < 36 or y1 > 1032:
            out.append(f"{label!r} leaves the safe area")
        for other, _, _, (a0, b0, a1, b1), *_ in p.runs[i + 1 :]:
            if other != label and min(x1, a1) - max(x0, a0) > 2 and min(y1, b1) - max(y0, b0) > 2:
                out.append(f"{label!r} overlaps {other!r}")
    return out


def checks():
    print(f"\n{'':24}{'contrast SDR':>13}{'HDR':>6}{'covers':>8}{'filled':>9}{'converted':>11}")

    def row(name, sdr, hdr, p):
        covers = (p.px[..., 3] > 0.05).mean()
        print(f"{name:24}{sdr:>13}{hdr:>6}{covers:8.0%}{p.filled / 1e6:7.2f}MP{p.booked.mean() * W * H / 1e6:9.2f}MP")

    for name in SCREENS:
        if name == "states":
            continue
        bare = layer(name, with_text=False)
        sdr, hdr = worst_contrast(bare), worst_contrast(layer(name, kit.HDR_GAIN, False))
        row(name, f"{sdr[0]:.1f}", f"{hdr[0]:.1f}", layer(name))
        for fault in layout_faults(bare):
            print("   !", fault)
    for name in ("resting", "seek-peek", "paused-settled"):
        p = Glass()
        kit.SCREENS[name][1](p, tint_of("tt15239678"))
        row(f"v2 {name}", "", "", p)


if __name__ == "__main__":
    want = sys.argv[1:]
    if want != ["--check"]:
        for key_ in SCREENS:
            if not want or any(w in key_ for w in want):
                render(key_)
    if not want or want == ["--check"]:
        checks()
