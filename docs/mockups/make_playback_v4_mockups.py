"""Renders docs/mockups/playback-v4-*.png, the mockups for docs/PLAYBACK-CONTROLS-V4.md.

    python docs/mockups/make_playback_v4_mockups.py           # every mockup, then the checks
    python docs/mockups/make_playback_v4_mockups.py stats     # only names containing "stats"
    python docs/mockups/make_playback_v4_mockups.py --check   # only the checks

Needs Pillow, numpy and, the first time, curl. Reuses the Painter stand-in, film frames and checks of the v3
generator without changing them. Titles are real; tracks, sizes, times, hosts and stats are illustrative.

The checks cover contrast over a full-white frame, text overlap, safe margins, smallest text, and how much of
the frame each screen touches. Fill is counted from the shapes. It is not a GPU timing.
"""

import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_playback_v3_mockups as v3  # noqa: E402
from make_controls_mockups import CREAM, FIRE, H, HDR_GAIN, HERE, INK, SAND, W, clock, rgba, text_w, time_w  # noqa: E402
from make_detail_mockups import fit  # noqa: E402

# ---- geometry (docs/PLAYBACK-CONTROLS-V4.md section 3) ----------------------------------------------

L, R = 96, 1824
LINE_Y = 960
ROW_T, ROW_H, ROW_Y = 984, 48, 1008
CHIP_T, CHIP_H = 980, 56
CELL = 56
STATS_X, STATS_T = 96, 48
CARD_W, CARD_STEP = 616, 34
CARD_COLS = (120, 258, 456)
PICK_W, PICK_ROW, PICK_END, PICK_MAX = 460, 56, 972, 5
SDR_A, HDR_A = 0.66, 0.78

LENGTH = 2 * 3600 + 46 * 60 + 6
AT = 3600 + 12 * 60 + 40
DUNE, BAD, WHITE = ("tt15239678", True), ("tt0903747", False), (None, False)


@lru_cache(maxsize=None)
def seek_mask(name, px):
    """rewind.svg, fast-forward.svg and chevron-left.svg."""
    k = px * 8 / 24
    im = Image.new("L", (px * 8, px * 8), 0)
    d = ImageDraw.Draw(im)
    if name == "chevron-left":
        pts = [(15 * k, 6 * k), (9 * k, 12 * k), (15 * k, 18 * k)]
        d.line(pts, fill=255, width=round(3 * k), joint="curve")
        for x, y in (pts[0], pts[-1]):
            d.ellipse([x - 1.5 * k, y - 1.5 * k, x + 1.5 * k, y + 1.5 * k], fill=255)
    else:
        for x in (2.6, 12.4):
            tri = [(x, 5), (x + 9, 12), (x, 19)]
            d.polygon([((24 - a if name == "rewind" else a) * k, b * k) for a, b in tri], fill=255)
    return np.asarray(im.resize((px, px), Image.LANCZOS))


class Bare(v3.Glass):
    """Rounded fills go through the SDF shader, so they are converted even when black (gfx.rs)."""

    def rect(self, x, y, w, h, rad, *args, **kw):
        if rad and w > 0 and h > 0:
            self.booked[max(0, int(y)) : int(y + h), max(0, int(x)) : int(x + w)] = True
        super().rect(x, y, w, h, rad, *args, **kw)

    def icon(self, name, cx, cy, px, col):
        if name in ("rewind", "forward", "chevron-left"):
            self.mask(seek_mask(name, int(px)), cx - px / 2, cy - px / 2, col)
        elif name == "chevron-right":
            self.mask(seek_mask("chevron-left", int(px))[:, ::-1], cx - px / 2, cy - px / 2, col)
        else:
            super().icon(name, cx, cy, px, col)


# ---- parts ------------------------------------------------------------------------------------------


def smoke(p, x, y, w, h, rad=None):
    """player_smoke: exact black, no tint, no rim, no shadow."""
    p.rect(x, y, w, h, h / 2 if rad is None else rad, (0, 0, 0, HDR_A if p.gain < 1 else SDR_A))


def handle(p, x, y=LINE_Y, focused=True, going=0):
    """The playhead. When the arrows move time it wears a chevron on each side: that is the skip control."""
    if not focused:
        p.disc(x, y, 22, (0, 0, 0, 0.72))
        p.disc(x, y, 14, rgba(CREAM))
        return
    p.rect(x - 52, y - 16, 104, 32, 16, (0, 0, 0, 0.94))
    p.disc(x, y, 20, rgba(FIRE))
    for side, name in ((-1, "chevron-left"), (1, "chevron-right")):
        p.icon(name, x + side * 32, y, 26, rgba(FIRE) if going == side else rgba(CREAM, 0.40 if going else 1.0))


def line(p, at, buffered=None, target=None, focused=True, x0=L, x1=R, y=LINE_Y):
    """Fractions of the length."""
    w = x1 - x0
    px = x0 + w * at
    smoke(p, x0 - 4, y - 7, w + 8, 14)
    p.rect(x0, y - 3, w, 6, 3, rgba(CREAM, 0.26))
    if buffered:
        p.rect(x0, y - 3, w * buffered, 6, 3, rgba(CREAM, 0.26))
    if target is None:
        p.rect(x0, y - 3, w * at, 6, 3, rgba(CREAM))
        handle(p, px, y, focused)
        return
    tx = x0 + w * target
    p.rect(x0, y - 3, min(px, tx) - x0, 6, 3, rgba(CREAM))
    p.rect(min(px, tx), y - 3, abs(tx - px), 6, 0, rgba(CREAM, 0.62))
    p.rect(px - 2, y - 7, 4, 14, 2, rgba(CREAM))
    handle(p, tx, y, True, 1 if target > at else -1)


def endless(p):
    """Length not known: a short line that fades away at both ends."""
    smoke(p, 956 - 240, LINE_Y - 7, 488, 14)
    p.grad_h(720, LINE_Y - 3, 240, 6, rgba(CREAM, 0), rgba(CREAM, 0.8))
    p.grad_h(960, LINE_Y - 3, 240, 6, rgba(CREAM, 0.8), rgba(CREAM, 0))
    handle(p, 960)


def dots(p, cx, cy, step=0):
    for i in range(3):
        p.disc(cx + (i - 1) * 11, cy, 7, rgba(CREAM, (1.0, 0.55, 0.28)[(step - i) % 3]))


def now(p, icon, at, two, one=None, pointer=None, x=L, cy=ROW_Y):
    """Left: what is happening. `pointer` adds the two keys only a pointer needs."""
    words = text_w(one, 28) if one else time_w(at, 28)
    keys, gap = (72, 14) if pointer else (0, 0)
    w = 52 + keys * 2 + gap + words + (14 + text_w(two, 24, False) if two else 0) + 22
    y = cy - ROW_H / 2
    smoke(p, x, y, w, ROW_H)
    if pointer:
        for name, kx, label in (("back", x, "−10"), ("forward", x + keys + 52, "+10")):
            if pointer == name:
                p.rect(kx, y, keys, ROW_H, 24, rgba(FIRE))
            p.text(label, kx + keys / 2, cy, 26, rgba(INK if pointer == name else CREAM), True, 1)
    if icon == "dots":
        dots(p, x + keys + 28, cy)
    else:
        p.icon(icon, x + keys + 28, cy, 28, rgba(CREAM))
    tx = x + keys * 2 + 52 + gap
    tx += p.text(one, tx, cy, 28, rgba(CREAM)) if one else p.time(at, tx, cy, 28, rgba(CREAM))
    if two:
        p.text(two, tx + 14, cy, 24, rgba(SAND), False)


def options(p, focus=None, values=("English 5.1", "Off", "Off"), off=(), right=R, cy=ROW_Y):
    """Right: Audio, Subtitles, Stats. Only the one the remote is on opens into words."""
    items = [("audio", "Audio", values[0]), ("cc", "Subtitles", values[1]), ("info", "Stats", values[2])]
    widths = [54 + text_w(k, 26) + 10 + text_w(v, 26, False) + 24 if k == focus else CELL for _, k, v in items]
    x, y = right - sum(widths), cy - ROW_H / 2
    smoke(p, x, y, right - x, ROW_H)
    for (icon, kind, value), w in zip(items, widths):
        lit = kind == focus
        if lit:
            p.rect(x, y, w, ROW_H, 24, rgba(FIRE))
            tx = x + 54 + p.text(kind, x + 54, cy, 26, rgba(INK)) + 10
            p.text(value, tx, cy, 26, rgba(INK), False)
        p.icon(icon, x + 30 if lit else x + w / 2, cy, 28, rgba(INK) if lit else rgba(CREAM, 0.36 if kind in off else 1.0))
        x += w


def amount(delta):
    """Signed from a minute up, so it cannot be read as a second clock time."""
    s = abs(int(delta))
    return f"{s} s" if s < 60 else ("−" if delta < 0 else "+") + clock(s)


def chip(p, delta, to, waiting=False, cx=960, cy=ROW_Y):
    """Centre: how far, and where you land. The glyph sits on the side you are heading for."""
    big, small = amount(delta), clock(to)
    w = 26 + 34 + 16 + text_w(big, 34) + 20 + time_w(small, 28) + 28
    x = cx - w / 2
    smoke(p, x, cy - CHIP_H / 2, w, CHIP_H)

    def glyph(gx):
        if waiting:
            dots(p, gx + 17, cy)
        else:
            p.icon("rewind" if delta < 0 else "forward", gx + 17, cy, 34, rgba(CREAM))

    if delta < 0:
        glyph(x + 26)
        tx = x + 76 + p.text(big, x + 76, cy, 34, rgba(CREAM)) + 20
        p.time(small, tx, cy, 28, rgba(SAND))
    else:
        tx = x + 28 + p.time(small, x + 28, cy, 28, rgba(SAND)) + 20
        tx += p.text(big, tx, cy, 34, rgba(CREAM)) + 16
        glyph(tx)


def note(p, one, two="", icon="alert", cx=960, cy=ROW_Y):
    """Centre: one short message. The alert is Cream, so that only focus is ever orange."""
    lead = 42 if icon else 0
    w = 26 + lead + text_w(one, 28) + (14 + text_w(two, 26, False) if two else 0) + 28
    x = cx - w / 2
    smoke(p, x, cy - CHIP_H / 2, w, CHIP_H)
    if icon:
        p.icon(icon, x + 26 + 15, cy - 1, 30, rgba(CREAM))
    tx = x + 26 + lead
    tx += p.text(one, tx, cy, 28, rgba(CREAM)) + 14
    p.text(two, tx, cy, 26, rgba(SAND), False)


def picker(p, rows, chosen, focus, more=False):
    h = 16 + len(rows) * PICK_ROW
    x, y = R - PICK_W, PICK_END - h
    smoke(p, x, y, PICK_W, h, 28)
    for i, (name, detail) in enumerate(rows):
        ry, lit = y + 8 + i * PICK_ROW, i == focus
        cy = ry + PICK_ROW / 2
        if lit:
            p.rect(x + 8, ry + 2, PICK_W - 16, PICK_ROW - 4, 22, rgba(FIRE))
        if i == chosen:
            p.icon("check", x + 38, cy, 24, rgba(INK if lit else CREAM))
        p.text(name, x + 66, cy, 26, rgba(INK if lit else CREAM), True)
        p.text(detail, x + PICK_W - 32, cy, 24, rgba(INK if lit else SAND), False, 2)
    if more:
        p.rect(x + PICK_W - 7, y + 30, 3, (h - 60) * 0.55, 1.5, rgba(CREAM, 0.5))


# ---- stats ------------------------------------------------------------------------------------------


def compact(p, values, x=STATS_X, y=STATS_T):
    """values: (text, warn) or (text, warn, aside). Hugs its words. The aside is quieter: it is a doubt, not a fault."""
    gap = 40
    values = [(*v, "")[:3] for v in values]
    w = 48 + sum(text_w(s, 24) + (34 if warn else 0) + (10 + text_w(aside, 24, False) if aside else 0) for s, warn, aside in values) + gap * (len(values) - 1)
    smoke(p, x, y, w, ROW_H)
    tx, cy = x + 24, y + ROW_H / 2
    for i, (s, warn, aside) in enumerate(values):
        if i:
            p.disc(tx - gap / 2, cy, 4, rgba(CREAM, 0.5))
        if warn:
            p.icon("alert", tx + 13, cy - 1, 26, rgba(CREAM))
            tx += 34
        tx += p.text(s, tx, cy, 24, rgba(CREAM))
        if aside:
            tx += 10 + p.text(aside, tx + 10, cy, 24, rgba(SAND), False)
        tx += gap
    return w


def card(p, rows, tail):
    """rows: (label, TV plays, Source says, warn). tail: (label, value)."""
    c1, c2, c3 = CARD_COLS
    end = STATS_X + CARD_W - 24
    y = STATS_T + 32
    smoke(p, STATS_X, STATS_T, CARD_W, 32 + (len(rows) + len(tail)) * CARD_STEP + 10 + 32, 28)
    p.text("TV plays", c2, y, 24, rgba(SAND), False)
    p.text("Source says", c3, y, 24, rgba(SAND), False)
    for label, plays, says, warn in rows:
        y += CARD_STEP
        p.text(label, c1, y, 24, rgba(SAND), False)
        if warn:
            p.icon("alert", c2 + 13, y - 1, 26, rgba(CREAM))
        x = c2 + (34 if warn else 0)
        quiet = plays in ("–", "Not reported")
        p.text(fit(plays, 24, not quiet, c3 - 12 - x), x, y, 24, rgba(SAND if quiet else CREAM), not quiet)
        p.text(fit(says, 24, False, end - c3), c3, y, 24, rgba(SAND), False)
    y += 10
    for label, value in tail:
        y += CARD_STEP
        p.text(label, c1, y, 24, rgba(SAND), False)
        p.text(fit(value, 24, True, end - c2), c2, y, 24, rgba(CREAM))


SHORT_OK = (("4K", False), ("Dolby Vision", False), ("DD+ 5.1", False, "Atmos not confirmed"), ("42 s ahead", False))
SHORT_WARN = (("4K", False), ("HDR10, not Dolby Vision", True), ("DD+ 5.1", False, "Atmos not confirmed"), ("42 s ahead", False))
SHORT_SNOW = (("4K", False), ("HDR10", False), ("DTS 5.1", False), ("42 s ahead", False))
TAIL = (("Buffer", "42 s ahead, waited once for 2.3 s"), ("Link", "store-031.weur.tb-cdn.st, MKV"))


def rows(colour="HDR10", warn=True, sound="DD+ 5.1", says="Atmos, unconfirmed", sound_warn=False):
    return (
        ("Picture", "3840 × 1608", "4K", False),
        ("Frame rate", "23.976 fps", "–", False),
        ("Colour", colour, "Dolby Vision", warn),
        ("Sound", sound, says, sound_warn),
        ("Bitrate", "Not reported", "54 Mb/s average", False),
    )


# ---- screens ----------------------------------------------------------------------------------------


def film(p, paused=False, focus=None, at=AT, length=LENGTH, buffered=0.455, target=None, icon=None, one=None, pointer=None, **kw):
    line(p, at / length, buffered, target and target / length, focused=focus is None and not pointer)
    now(p, icon or ("play" if paused else "pause"), clock(at), f"{clock(length - at)} left", one, pointer)
    options(p, focus, **kw)


def episode(p, **kw):
    film(p, at=21 * 60 + 8, length=47 * 60, buffered=0.52, values=("English 5.1", "English", "Off"), **kw)


def seek(p, delta, with_line=True):
    if with_line:
        line(p, AT / LENGTH, 0.455, (AT + delta) / LENGTH)
    chip(p, delta, AT + delta)


def black(p):
    p.rect(0, 0, W, H, 0, (0, 0, 0, 1))


def starting(p):
    black(p)
    p.text("Dune: Part Two", L, LINE_Y - 4, 34, rgba(CREAM))
    dots(p, L + 16, ROW_Y)
    p.text("Starting", L + 46, ROW_Y, 28, rgba(CREAM))
    p.text("4K  ·  Dolby Vision  ·  Atmos", L + 46 + text_w("Starting", 28) + 20, ROW_Y, 24, rgba(SAND), False)


def pill(p, x, label, focused):
    w = text_w(label, 26) + 56
    p.rect(x, ROW_T, w, ROW_H, 24, rgba(FIRE) if focused else rgba(CREAM, 0.14))
    p.text(label, x + 28, ROW_Y, 26, rgba(INK if focused else CREAM))
    return w


def failed(p):
    black(p)
    p.icon("alert", L + 15, LINE_Y - 12, 30, rgba(CREAM))
    x = L + 44 + p.text("This source stopped playing", L + 44, LINE_Y - 11, 28, rgba(CREAM)) + 20
    p.text("TV error 204", x, LINE_Y - 11, 24, rgba(SAND), False)
    pill(p, L + pill(p, L, "Try again", True) + 12, "Other sources", False)


def pointed(p):
    episode(p, pointer="forward")
    cx, cy = 282, 1034
    for d, col in ((34, (0, 0, 0, 0.55)), (26, rgba(CREAM, 0.96)), (10, rgba(FIRE))):
        p.disc(cx, cy, d, col)


AUDIO = [("English", "DD+ 5.1"), ("English", "AAC Stereo"), ("French", "DD 5.1"), ("Spanish", "DD 5.1")]
SUBS = [("Off", ""), ("English", "SRT"), ("English", "PGS"), ("Arabic", "SRT"), ("French", "SRT")]


def both(*parts):
    return lambda p: [part(p) for part in parts] and None


def sheet(p, title):
    p.rect(0, 0, W, H, 0, rgba((0.26, 0.26, 0.27)))
    p.text(title, L, 84, 40, rgba(CREAM))


def label(p, s, x, y, bold=False):
    p.text(s, x, y, 24, rgba(CREAM), bold)


def states(p):
    sheet(p, "Playback v4, every part")
    label(p, "The line and its handle", L, 156, True)
    for i, (name, kw) in enumerate((
        ("Arrows move time", {}), ("Remote is on an option", dict(focused=False)),
        ("Going forward", dict(target=0.62)), ("Going back", dict(target=0.28)),
    )):
        y = 212 + i * 60
        label(p, name, L, y)
        line(p, 0.44, 0.52, x0=440, x1=1000, y=y, **kw)

    label(p, "Left: what is happening", L, 476, True)
    for i, (name, args) in enumerate((
        ("Playing", ("pause", "1:12:40", "1:33:26 left")), ("Paused", ("play", "1:12:40", "1:33:26 left")),
        ("Loading", ("dots", "1:12:40", "1:33:26 left", "Loading 40%")), ("No length", ("pause", "31:20", "Length not known")),
        ("Paused, left alone", ("play", "1:12:40", "")),
    )):
        y = 532 + i * 64
        label(p, name, L, y)
        now(p, *args, x=440, cy=y)
    label(p, "With a pointer", L, 852)
    now(p, "pause", "1:12:40", "1:33:26 left", pointer="back", x=440, cy=852)

    label(p, "Right: options", 1120, 156, True)
    for i, (focus, off) in enumerate(((None, ()), ("Audio", ()), ("Subtitles", ()), ("Stats", ()), (None, ("Subtitles",)))):
        y = 212 + i * 60
        label(p, ("Resting", "Audio", "Subtitles", "Stats", "No subtitles in the file")[i], 1120, y)
        options(p, focus, off=off, cy=y)

    label(p, "Centre: one message at a time", 1120, 536, True)
    for i, (name, draw) in enumerate((
        ("Back", lambda y: chip(p, -20, AT - 20, cx=1624, cy=y)), ("Forward", lambda y: chip(p, 30, AT + 30, cx=1624, cy=y)),
        ("Held", lambda y: chip(p, 1100, AT + 1100, cx=1624, cy=y)), ("Jump sent, waiting", lambda y: chip(p, 30, AT + 30, True, cx=1624, cy=y)),
        ("Refused", lambda y: note(p, "Couldn't jump", cx=1624, cy=y)), ("First Back", lambda y: note(p, "Back again to stop", icon=None, cx=1624, cy=y)),
    )):
        y = 594 + i * 70
        label(p, name, 1120, y)
        draw(y)


SOUND = (
    ("Atmos", "eac3, 6 channels", "DD+ 5.1", False, "DD+ 5.1", "Atmos, unconfirmed"),
    ("Atmos", "truehd, 8 channels", "TrueHD 7.1", False, "TrueHD 7.1", "Atmos, unconfirmed"),
    ("Atmos", "aac, 2 channels", "AAC Stereo, not Atmos", True, "AAC Stereo", "Atmos"),
    ("Atmos", "ac3, 6 channels", "DD 5.1, not Atmos", True, "DD 5.1", "Atmos"),
    ("Atmos", "nothing yet", "–", False, "–", "Atmos"),
    ("DD+", "eac3, 6 channels", "DD+ 5.1", False, "DD+ 5.1", "DD+"),
    ("TrueHD", "truehd, 8 channels", "TrueHD 7.1", False, "TrueHD 7.1", "TrueHD"),
    ("DTS-HD", "dts, 6 channels", "DTS 5.1", False, "DTS 5.1", "DTS-HD"),
)


def sound(p):
    sheet(p, "Sound: what the label claims, what the TV reports")
    for x, s in ((L, "Source says"), (320, "TV reports"), (650, "Short stats show"), (1190, "Full stats: TV plays"), (1520, "Source says")):
        label(p, s, x, 170, True)
    for i, (says, reports, short, warn, plays, source) in enumerate(SOUND):
        y = 240 + i * 84
        label(p, says, L, y)
        label(p, reports, 320, y)
        if short == "–":
            label(p, "left out until the TV reports it", 650, y)
        else:
            compact(p, ((short, warn, "Atmos not confirmed" if "unconfirmed" in source else ""),), 650, y - 24)
        smoke(p, 1166, y - 24, 658, 48, 20)
        if warn:
            p.icon("alert", 1203, y - 1, 26, rgba(CREAM))
        p.text(plays, 1190 + (34 if warn else 0), y, 24, rgba(CREAM))
        p.text(source, 1520, y, 24, rgba(SAND), False)
    label(p, "DD+ and TrueHD can carry Atmos, but the TV reports only DD+ or TrueHD. So the claim is marked, never repeated as fact.", L, 944)
    label(p, "The triangle is kept for formats that cannot carry Atmos at all. There the label is wrong for this track.", L, 984)


SCREENS = {
    "paused": (DUNE, lambda p: film(p, paused=True)),
    "paused-white": (WHITE, lambda p: film(p, paused=True)),
    "playing": (BAD, episode),
    "options": (WHITE, lambda p: film(p, focus="Subtitles")),
    "paused-rest": (DUNE, lambda p: now(p, "play", clock(AT), "")),
    "skip-forward": (WHITE, lambda p: seek(p, 30, False)),
    "skip-back": (BAD, lambda p: chip(p, -20, 20 * 60 + 48)),
    "scrub": (DUNE, lambda p: seek(p, 18 * 60 + 20)),
    "scrub-controls": (WHITE, lambda p: (film(p, target=AT - 760, paused=True), chip(p, -760, AT - 760)) and None),
    "picker-audio": (DUNE, both(lambda p: picker(p, AUDIO, 0, 1), lambda p: options(p, "Audio"))),
    "picker-subtitles": (WHITE, both(lambda p: picker(p, SUBS, 0, 1, True), lambda p: options(p, "Subtitles"))),
    "stats-short": (DUNE, lambda p: compact(p, SHORT_WARN) and None),
    "stats-short-controls": (WHITE, both(lambda p: compact(p, SHORT_SNOW), lambda p: film(p, focus="Stats", values=("English 5.1", "Off", "Short")))),
    "stats-full": (DUNE, lambda p: card(p, rows(), TAIL)),
    "stats-atmos": (BAD, lambda p: card(p, rows("Dolby Vision", False), TAIL)),
    "stats-everything": (WHITE, both(lambda p: card(p, rows(), TAIL), lambda p: picker(p, AUDIO, 0, 1), lambda p: options(p, "Audio", ("English 5.1", "Off", "Full")))),
    "loading": (DUNE, lambda p: now(p, "dots", "", "", "Loading 40%")),
    "loading-controls": (WHITE, lambda p: film(p, buffered=0.4385, icon="dots", one="Loading 40%")),
    "starting": (DUNE, starting),
    "unknown-length": (BAD, lambda p: (endless(p), now(p, "pause", "31:20", "Length not known"), options(p)) and None),
    "refused": (WHITE, both(film, lambda p: note(p, "Couldn't jump"))),
    "stop": (BAD, lambda p: note(p, "Back again to stop", icon=None)),
    "failed": (DUNE, failed),
    "pointer": (BAD, pointed),
    "stats-sound": (None, sound),
    "states": (None, states),
}


def layer(name, gain=1.0, with_text=True):
    p = Bare(gain, with_text)
    SCREENS[name][1](p)
    return p


def composed(name):
    p, scene = layer(name), SCREENS[name][0]
    return p.px[..., :3] + (v3.frame(*scene) if scene else 0) * (1 - p.px[..., 3:])


def save(name, pixels):
    path = HERE / f"playback-v4-{name}.png"
    Image.fromarray((np.clip(pixels, 0, 1) * 255 + 0.5).astype(np.uint8)).save(path, optimize=True)
    print(path.name)


def touched(p):
    return (p.px[..., 3] > 0.05).mean()


def compare():
    """v3 beside v4 on the same frame, with the share of the frame each one touches."""
    p = Bare()
    sheet(p, "v3 and v4 on the same frame")
    tw, th = 760, 428
    tiles = []
    for i, (name, what) in enumerate((("paused", "controls"), ("stats-full", "full stats"))):
        for j, (tag, over) in enumerate((("v3", v3.layer(name)), ("v4", layer(name)))):
            x, y = L + j * (R - L - tw), 154 + i * 472
            tiles.append((over.px[..., :3] + v3.frame(*DUNE) * (1 - over.px[..., 3:]), x, y))
            label(p, f"{tag} {what}: touches {touched(over):.1%} of the frame", x, y - 22, True)
    out = p.px[..., :3].copy()
    for shot, x, y in tiles:
        im = Image.fromarray((np.clip(shot, 0, 1) * 255 + 0.5).astype(np.uint8)).resize((tw, th), Image.LANCZOS)
        out[y : y + th, x : x + tw] = np.asarray(im, np.float32) / 255
    save("compare", out)

def checks():
    print(f"\n{'':24}{'contrast SDR':>13}{'HDR':>6}{'touches':>9}{'filled':>9}{'converted':>11}")
    for name in SCREENS:
        if SCREENS[name][0] is None:
            continue
        bare, p = layer(name, with_text=False), layer(name)
        sdr, hdr = v3.worst_contrast(bare), v3.worst_contrast(layer(name, HDR_GAIN, False))
        print(f"{name:24}{sdr[0]:13.1f}{hdr[0]:6.1f}{touched(p):9.1%}{p.filled / 1e6:7.2f}MP{p.booked.mean() * W * H / 1e6:9.2f}MP")
        for fault in v3.layout_faults(bare):
            print("   !", fault)
    for name in ("paused", "skip", "stats-bar", "stats-full", "stats-full-everything"):
        p = v3.layer(name)
        print(f"{'v3 ' + name:43}{touched(p):9.1%}{p.filled / 1e6:7.2f}MP{p.booked.mean() * W * H / 1e6:9.2f}MP")


if __name__ == "__main__":
    want = sys.argv[1:]
    if want != ["--check"]:
        for name_ in SCREENS:
            if not want or any(w in name_ for w in want):
                save(name_, composed(name_))
        if not want or any(w in "compare" for w in want):
            compare()
    if not want or want == ["--check"]:
        checks()
