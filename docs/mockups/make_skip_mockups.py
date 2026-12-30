"""Renders docs/mockups/skip-*.png, the mockups for docs/SKIP-INTRO-DESIGN.md.

    python docs/mockups/make_skip_mockups.py           # every mockup, then the checks
    python docs/mockups/make_skip_mockups.py outro     # only names containing "outro"
    python docs/mockups/make_skip_mockups.py --check   # only the checks

Needs Pillow and numpy. Reuses the parts and checks of the v4 generator without changing them. Every frame is
drawn here from fixed seeds, nothing is downloaded, so two runs give the same bytes. Subtitles and credits
belong to the picture, not to the overlay. Times are illustrative.

The checks cover contrast over a full-white frame, text overlap, safe margins, smallest text, the share of the
frame each screen touches, and that the prompts keep clear of every other part of the player.
"""

import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_controls_mockups as kit  # noqa: E402
import make_playback_v3_mockups as v3  # noqa: E402
import make_playback_v4_mockups as v4  # noqa: E402
from make_controls_mockups import CREAM, FIRE, H, HDR_GAIN, HERE, INK, SAND, W, clock, rgba, text_w  # noqa: E402
from make_detail_mockups import wrap  # noqa: E402

# ---- geometry (docs/SKIP-INTRO-DESIGN.md section 4) -------------------------------------------------

RIGHT, BOTTOM = 1824, 872
PILL_H = 56
CARD_W, CARD_H, CARD_LINE = 460, 104, 34
DISC = 64
TITLE_W = CARD_W - 28 - 24 - DISC - 20
SUBS = (372, 880, 1548, 1010)  # assumed, see section 12

LENGTH = 47 * 60
INTRO = (45, 115)


# ---- parts ------------------------------------------------------------------------------------------


def pill(p, label, lit, right=RIGHT, bottom=BOTTOM):
    w = 28 + text_w(label, 28) + 14 + 28 + 24
    x, y, cy = right - w, bottom - PILL_H, bottom - PILL_H / 2
    if lit:
        p.rect(x, y, w, PILL_H, 28, rgba(FIRE))
    else:
        v4.smoke(p, x, y, w, PILL_H, 28)
    ink = rgba(INK if lit else CREAM)
    p.text(label, x + 28, cy, 28, ink)
    p.icon("forward", right - 24 - 14, cy, 28, ink)
    return x, y, right, bottom


def card(p, code, title, state="ready", secs=None, lit=True, right=RIGHT, bottom=BOTTOM):
    """state: ready, finding or missing. Only a ready card can be lit."""
    lines = wrap(title, 28, TITLE_W, 2, True)
    h = CARD_H + CARD_LINE * (len(lines) - 1)
    x, y = right - CARD_W, bottom - h
    v4.smoke(p, x, y, CARD_W, h, 28)
    first = {"finding": "Finding a source", "missing": "No source found"}.get(state) or (f"Next in {secs} s" if secs else "Next episode")
    p.text(f"{first}  ·  {code}", x + 28, y + 34, 24, rgba(SAND), False)
    for i, line in enumerate(lines):
        p.text(line, x + 28, y + 70 + i * CARD_LINE, 28, rgba(CREAM))
    cx, cy = right - 20 - DISC / 2, y + h / 2
    lit = lit and state == "ready"
    if state != "missing":
        p.disc(cx, cy, DISC, rgba(FIRE) if lit else rgba(CREAM, 0.14))
    if state == "finding":
        v4.dots(p, cx, cy)
    else:
        p.icon("alert" if state == "missing" else "next", cx, cy, 30, rgba(INK if lit else CREAM))
    return x, y, right, bottom


def film(p, at, focus=None, prompt=False):
    """The v4 controls. The line gives up its lit handle when the remote is on the prompt."""
    v4.line(p, at / LENGTH, min(1, at / LENGTH + 0.04), focused=focus is None and not prompt)
    v4.now(p, "pause", clock(at), f"{clock(LENGTH - at)} left")
    v4.options(p, focus, values=("English 5.1", "English", "Off"))


# ---- pictures ---------------------------------------------------------------------------------------


def on(scene, draw):
    p = kit.Layer()
    draw(p)
    return p.px[..., :3] + scene * (1 - p.px[..., 3:])


def subtitles(p):
    for i, s in enumerate(("We should have left before", "the harbour froze over.")):
        for dx, dy in ((-2, 0), (2, 0), (0, -2), (0, 2), (2, 2)):
            p.text(s, W / 2 + dx, 902 + i * 58 + dy, 46, (0, 0, 0, 0.9), False, 1)
        p.text(s, W / 2, 902 + i * 58, 46, (0.94, 0.94, 0.94, 1), False, 1)


ROLL = (
    ("Directed by", "Ines Marlow"), ("Written by", "Tomas Reyes"), ("Produced by", "Hana Okafor"),
    ("Director of photography", "Leo Brandt"), ("Production designer", "Mira Sandoval"), ("Edited by", "Owen Achterberg"),
    ("Music by", "Sofia Lindqvist"), ("Costume designer", "Dev Marchetti"), ("Casting by", "Ruth Adeyemi"),
)


def roll(p):
    for i, (job, name) in enumerate(ROLL):
        y = 90 + i * 112
        p.text(job, W / 2 - 20, y, 30, (0.55, 0.55, 0.57, 1), False, 2)
        p.text(name, W / 2 + 20, y, 34, (0.86, 0.86, 0.87, 1), True)


@lru_cache(maxsize=None)
def picture(name):
    if name == "harbour":
        return on(kit.scene_harbour(), subtitles)
    if name == "credits":
        return on(np.zeros((H, W, 3), np.float32) + 0.012, roll)
    return kit.scene_whiteout()


# ---- sheets -----------------------------------------------------------------------------------------


def states(p):
    v4.sheet(p, "Skip and next episode, every state")
    v4.label(p, "Pill", 96, 156, True)
    for i, (name, words, lit) in enumerate((
        ("On the picture: OK skips", "Skip intro", True), ("With the controls: remote is elsewhere", "Skip intro", False),
        ("Recap", "Skip recap", True), ("Credits with a scene after them", "Skip credits", True),
    )):
        y = 226 + i * 92
        v4.label(p, name, 96, y)
        pill(p, words, lit, 900, y + 28)
    v4.label(p, "After OK", 96, 594)
    v4.chip(p, 70, 115, True, cx=740, cy=594)
    v4.label(p, "Landed", 96, 686)
    v4.chip(p, 70, 115, cx=740, cy=686)
    v4.label(p, "Back on the card", 96, 778)
    v4.note(p, "Will stop at the end", icon=None, cx=740, cy=778)
    v4.label(p, "Nothing known, too short, or past it", 96, 870)
    v4.label(p, "nothing is drawn", 640, 870)

    v4.label(p, "Card", 1010, 156, True)
    long = "The One Where Everybody Finally Finds Out About the Lighthouse"
    y = 198
    for name, args in (
        ("OK plays it", dict(title="Low Tide")), ("Last 10 s", dict(title="Low Tide", secs=8)),
        ("Controls open", dict(title="Low Tide", lit=False)), ("Long title", dict(title=long)),
        ("Finding", dict(title="Low Tide", state="finding")), ("No source", dict(title="Low Tide", state="missing")),
    ):
        h = 138 if args["title"] == long else 104
        v4.label(p, name, 1010, y + h / 2)
        card(p, "S3 E8", bottom=y + h, **args)
        y += h + 22


def zones(p):
    """Where everything in the player can be, so the prompt's place can be checked by eye."""
    v4.sheet(p, "")
    p.text("Where the prompts sit", 760, 200, 40, rgba(CREAM))
    v4.label(p, "They share their corner with the track list only, and hide while it is open.", 760, 252)
    for name, (x0, y0, x1, y1), a in (*PARTS, ("Subtitles, assumed", SUBS, 0.10)):
        p.rect(x0, y0, x1 - x0, y1 - y0, 12, rgba(CREAM, a))
        p.ring(x0, y0, x1 - x0, y1 - y0, 12, 2, rgba(CREAM, 0.5))
        if name == "Track list":
            v4.label(p, "Track list, prompt hidden", x0 + 20, y0 + 28)
        elif name != "Line and handle":
            v4.label(p, name, x0 + 20, y0 + (28 if y1 - y0 > 60 else (y1 - y0) / 2))
    v4.label(p, "Line and handle", 110, 914)
    p.ring(96, 54, 1728, 972, 0, 2, rgba(FIRE))
    v4.label(p, "5% safe area", 1640, 82)
    x0, y0, x1, y1 = CARD_BOX
    p.rect(x0, y0, x1 - x0, y1 - y0, 28, (0, 0, 0, 0.35))
    v4.label(p, "Card, two lines", x0 + 24, y0 + 30)
    pill(p, "Skip intro", True)


PARTS = (
    ("Stats, full", (96, 48, 712, 360), 0.10),
    ("Track list", (1364, 676, 1824, 972), 0.06),
    ("Line and handle", (92, 938, 1828, 982), 0.16),
    ("Left pill", (96, 984, 470, 1032), 0.16),
    ("Skip chip, notes", (700, 980, 1220, 1036), 0.16),
    ("Options", (1430, 984, 1824, 1032), 0.16),
)
CARD_BOX = (RIGHT - CARD_W, BOTTOM - CARD_H - CARD_LINE, RIGHT, BOTTOM)


# ---- screens ----------------------------------------------------------------------------------------

LONG = "The One Where Everybody Finally Finds Out About the Lighthouse"
AT_INTRO, AT_CREDITS = 52, LENGTH - 58


def all_of(*parts):
    return lambda p: [part(p) for part in parts] and None


SCREENS = {
    "intro-focused": ("harbour", lambda p: pill(p, "Skip intro", True)),
    "intro-available": ("harbour", all_of(lambda p: film(p, AT_INTRO), lambda p: pill(p, "Skip intro", False))),
    "intro-controls-focused": ("harbour", all_of(lambda p: film(p, AT_INTRO, prompt=True), lambda p: pill(p, "Skip intro", True))),
    "intro-white": ("white", all_of(lambda p: film(p, AT_INTRO), lambda p: pill(p, "Skip intro", False))),
    "intro-skipping": ("harbour", lambda p: v4.chip(p, INTRO[1] - AT_INTRO, INTRO[1], True)),
    "intro-skipped": ("harbour", lambda p: v4.chip(p, INTRO[1] - AT_INTRO, INTRO[1])),
    "intro-unavailable": ("harbour", lambda p: film(p, AT_INTRO)),
    "outro-next": ("credits", lambda p: card(p, "S3 E8", "Low Tide")),
    "outro-next-countdown": ("credits", lambda p: card(p, "S3 E8", "Low Tide", secs=8)),
    "outro-next-long": ("white", all_of(lambda p: film(p, AT_CREDITS), lambda p: card(p, "S12 E104", LONG, lit=False))),
    "outro-next-finding": ("credits", lambda p: card(p, "S3 E8", "Low Tide", "finding")),
    "outro-next-unavailable": ("credits", lambda p: card(p, "S3 E8", "Low Tide", "missing")),
    "outro-dismissed": ("credits", lambda p: v4.note(p, "Will stop at the end", icon=None)),
    "outro-credits-scene": ("credits", lambda p: pill(p, "Skip credits", True)),
    "states": (None, states),
    "zones": (None, zones),
}


def layer(name, gain=1.0, with_text=True):
    p = v4.Bare(gain, with_text)
    SCREENS[name][1](p)
    return p


def save(name):
    p, scene = layer(name), SCREENS[name][0]
    out = p.px[..., :3] + (picture(scene) if scene else 0) * (1 - p.px[..., 3:])
    path = HERE / f"skip-{name}.png"
    Image.fromarray((np.clip(out, 0, 1) * 255 + 0.5).astype(np.uint8)).save(path, optimize=True)
    print(path.name)


# ---- checks -----------------------------------------------------------------------------------------


def apart(a, b):
    return a[2] <= b[0] or b[2] <= a[0] or a[3] <= b[1] or b[3] <= a[1]


def checks():
    faults = 0
    print(f"\n{'':24}{'contrast SDR':>13}{'HDR':>6}{'touches':>9}{'filled':>9}")
    for name, (scene, _) in SCREENS.items():
        if scene is None:
            continue
        bare, p = layer(name, with_text=False), layer(name)
        sdr, hdr = v3.worst_contrast(bare), v3.worst_contrast(layer(name, HDR_GAIN, False))
        print(f"{name:24}{sdr[0]:13.1f}{hdr[0]:6.1f}{v4.touched(p):9.2%}{p.filled / 1e6:7.2f}MP")
        for fault in v3.layout_faults(bare):
            faults += 1
            print("   !", fault)
    p = v4.Bare()
    boxes = {f"pill {s!r}": pill(p, s, True) for s in ("Skip intro", "Skip recap", "Skip credits")} | {"card, two lines": CARD_BOX}
    print()
    for name, box in boxes.items():
        hits = [part for part, other, _ in (*PARTS, ("Subtitles", SUBS, 0)) if not apart(box, other)]
        print(f"{name:24}x {box[0]:.0f}..{box[2]}  y {box[1]:.0f}..{box[3]}  meets: {', '.join(hits) or 'nothing'}")
        faults += any(hit != "Track list" for hit in hits)
    print(f"\n{faults} faults")
    return faults


if __name__ == "__main__":
    want = sys.argv[1:]
    if want != ["--check"]:
        for name_ in SCREENS:
            if not want or any(w in name_ for w in want):
                save(name_)
    if not want or want == ["--check"]:
        sys.exit(bool(checks()))
