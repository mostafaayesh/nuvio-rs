"""Renders the animated launch splash (docs/SPLASH-REDESIGN.md).

    python docs/mockups/make_splash_redesign.py            # assets, keyframes, storyboard, then the checks
    python docs/mockups/make_splash_redesign.py preview    # splash-redesign-preview.webp, 60 fps (slow)
    python docs/mockups/make_splash_redesign.py check      # the checks alone, writes nothing

Needs Pillow and numpy. No randomness, network or timestamps: the same Pillow gives the same bytes.
Every frame, including the system splash, is composed from brand/splash-kit.png with the primitives the
app has. `GlPen` stands in for nuvio_ui::Painter, with fs_src.frag's edge ramp and the framebuffer's 8-bit
rounding after every draw. Home is the mock from make_brand_assets.py.
"""

import hashlib
import io
import math
import sys
from functools import lru_cache

sys.dont_write_bytecode = True

import numpy as np
from PIL import Image, ImageDraw

import make_brand_assets as brand
from make_brand_assets import CARD, CREAM, FIRE, H, HERE, OUT, PKG, SAND, W, Pen, cover, face, in_out_cubic, lerp, out_cubic, rgb, span

# ---- geometry ---------------------------------------------------------------------------------------

UNIT = 5
WORD_TOP = 464
brand.UNIT, brand.WORD_TOP, brand.EM = UNIT, WORD_TOP, brand.MARK_H * UNIT / brand.X_HEIGHT
BASE = WORD_TOP + brand.MARK_H * UNIT
LAMP_R = brand.LAMP[2] * UNIT
BOXES, WORD_MASK = brand.word()
X0 = BOXES[0][1]
POST = next(b for b in BOXES if b[0] == "ı")
START = (X0 + brand.LAMP[0] * UNIT, 636)  # in the n's doorway, resting on the crest
PERCH = ((POST[1] + POST[2]) / 2, WORD_TOP - 22 - LAMP_R)  # the dot of the i
APEX = 236  # lamp centre at the top of the leap

BAND = (460, 250)  # y, height of the plate and of the lit word
FAR = (548, 116)
MID = (604, 106)
FRONT = (470, 240)
HORIZON = BAND[0] + BAND[1]  # everything below is black and never drawn
GUTTER = 2
RIM = 3

# Light on the word: reach in px at strength 1, and the colour inside each reach.
REACH = [r * UNIT for r in brand.REACH]
LIGHT = brand.LIGHT
NIGHT, LIT = 0.80, 2.20  # strength in the doorway, strength on the perch

# Light in the valley: flat discs around the perch, biggest drawn first.
SKY = [(150, "#7A3340"), (290, "#582634"), (480, "#3A1A29"), (730, "#23111D"), (1060, "#130A12")]
FAR_TONES = ["#43202C", "#321824", "#23111B", "#180C14", "#0F080D"]
MID_TONES = ["#27121C", "#1D0E16", "#150A10", "#0E070B", "#090507"]
FAR_RIM = ["#D0744A", "#9A4A3E", "#5C2B33", "#33191F", "#180C14"]
MID_RIM = ["#8F4238", "#6A3033", "#401F28", "#24121A", "#0E070B"]
RIDGE_REACH = [210, 380, 600, 860]

# ---- time (ms) --------------------------------------------------------------------------------------

STILL = 80  # nothing moves: covers the system-to-app swap
LEAP_AT, LEAP = 200, 480
LAND = LEAP_AT + LEAP
SETTLE = 220
OPEN, OPEN_STEP = 420, 45
DAWN = 360
END = 1300
EXIT_DARK, EXIT_FLIGHT, EXIT_HOME, EXIT = 160, 360, 300, 460


def soft(d):
    """fs_src.frag's coverage: 1 - smoothstep(-1, 1, d)."""
    s = np.clip((d + 1) / 2, 0, 1)
    return 1 - s * s * (3 - 2 * s)


class GlPen(Pen):
    def _over(self, at, col, a):
        super()._over(at, col, a)
        self.px[at] = np.floor(np.clip(self.px[at], 0, 1) * 255 + 0.5) / 255

    def rect(self, x, y, w, h, r, top, bot=None):
        if r < 0.5:
            return super().rect(x, y, w, h, r, top, bot)
        box = self._box(x - 1, y - 1, w + 2, h + 2)
        if box:
            at, xs, ys = box
            self._over(at, np.array(top[:3]), soft(brand.sd_box(xs, ys, x, y, w, h, min(r, w / 2, h / 2))) * top[3])


def far_crest(x):
    return 598 - 26 * np.sin(x / 236 + 0.5) - 11 * np.sin(x / 97 + 1.9) - 4 * np.sin(x / 41)


def mid_crest(x):
    return 648 + 18 * np.sin(x / 301 + 1.1) + 8 * np.sin(x / 113 + 0.4) + 3 * np.sin(x / 37 + 2)


def front_crest(x):
    """Low under the word, so only its feet are hidden, and climbing at both edges."""
    away = np.clip(np.abs(x - 960) - 560, 0, None) / 400
    return BASE - 9 + 4 * np.sin(x / 173 + 0.8) + 2 * np.sin(x / 61) - 46 * away**1.6


# x, height, half width. The two small ones stand in front of letters.
PINES = [(70, 150, 40), (152, 112, 31), (246, 74, 22), (318, 50, 16), (752, 58, 18), (1512, 52, 17), (1590, 84, 25), (1688, 128, 35), (1786, 96, 28), (1868, 150, 41)]


def pine_cover(x, y):
    """Three stacked triangles and a trunk, flat black."""
    out = np.zeros(x.shape)
    for px, h, w in PINES:
        foot = float(front_crest(np.array(float(px)))) + 6
        for k in range(3):
            top, bottom = foot - h * (1 - 0.24 * k), foot - h * (0.52 - 0.22 * k)
            half = w * (0.56 + 0.22 * k)
            slope = half / (bottom - top)
            d = np.maximum((np.abs(x - px) - (y - top) * slope) / math.hypot(1, slope), y - bottom)
            out = np.maximum(out, cover(d))
        out = np.maximum(out, cover(np.maximum(np.abs(x - px) - h * 0.03, foot - h * 0.12 - y)) * (y < foot))
    return out


def hill(x, y):
    """The black hill with its pines, and the lit line along its crest, which nothing interrupts."""
    crest = front_crest(x)
    edge = np.clip((960 - np.abs(x - 960) - 96) / 260, 0, 1)
    line = cover(crest - y) * (1 - cover(crest + RIM - y)) * 0.72 * edge
    return np.maximum(cover(crest - y), pine_cover(x, y)), line


def rings(x, y, centre, reaches, tones):
    d = np.hypot(x - centre[0], y - centre[1])
    out = np.broadcast_to(np.array(tones[-1], float), (*d.shape, 3)).copy()
    for reach, tone in zip(reversed(reaches), reversed(tones[:-1])):
        c = soft(d - reach)[..., None]
        out = out * (1 - c) + np.array(tone) * c
    return out


def grid(y0, h):
    ys, xs = np.mgrid[y0 : y0 + h, 0:W].astype(np.float64)
    return xs + 0.5, ys + 0.5


# ---- the kit: one RGBA atlas, straight alpha --------------------------------------------------------


def build_kit():
    rows = []
    x, y = grid(*BAND)
    word = np.maximum(WORD_MASK[BAND[0] : BAND[0] + BAND[1]], brand.n_cover(x, y, UNIT, X0, WORD_TOP))
    solid, line = hill(x, y)
    holes = word * (1 - solid) + line
    # plate: black with the word and the crest line cut out of it
    rows.append(np.dstack([np.zeros((*x.shape, 3)), 1 - holes]))
    # word, lit from the perch (feet included; the hill is drawn over them)
    rows.append(np.dstack([rings(x, y, PERCH, [r * LIT for r in REACH], LIGHT), word]))
    for (y0, h), crest_of, tones, rim in ((FAR, far_crest, FAR_TONES, FAR_RIM), (MID, mid_crest, MID_TONES, MID_RIM)):
        x, y = grid(y0, h)
        d = y - crest_of(x)
        px = rings(x, y, PERCH, RIDGE_REACH, [rgb(c) for c in tones])
        lit = rings(x, y, PERCH, RIDGE_REACH, [rgb(c) for c in rim])
        c = cover(d - 2.5)[..., None]
        rows.append(np.dstack([px * (1 - c) + lit * c, cover(-d)]))
    x, y = grid(*FRONT)
    lit = rings(x, y, PERCH, [r * LIT for r in REACH], LIGHT)
    solid, line = hill(x, y)
    rows.append(np.dstack([lit * (line / np.maximum(solid, 1e-6))[..., None], solid]))
    gap = np.zeros((GUTTER, W, 4))
    sheet = np.concatenate([np.concatenate([r, gap]) for r in rows])
    return Image.fromarray((np.clip(sheet, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")


def kit_rows():
    out, y = {}, 0
    for name, (_, h) in (("plate", BAND), ("word", BAND), ("far", FAR), ("mid", MID), ("front", FRONT)):
        out[name] = (y, h)
        y += h + GUTTER
    return out


@lru_cache(maxsize=1)
def kit():
    px = np.asarray(build_kit(), np.float64) / 255
    return {name: px[y : y + h] for name, (y, h) in kit_rows().items()}


# ---- the animation: a pure function of time ---------------------------------------------------------


def dip(t):
    """0 to 1 to 0: what landing does to the lamp and the post."""
    s = min(max((t - LAND) / SETTLE, 0), 1)
    return math.sin(math.pi * s) * (1 - s) / 0.58


def lamp_at(t):
    """Centre x, centre y, width, height."""
    s = min(max((t - LEAP_AT) / LEAP, 0), 1)
    up, down = START[1] - APEX, PERCH[1] - APEX
    top = math.sqrt(up) / (math.sqrt(up) + math.sqrt(down))
    x = lerp(START[0], PERCH[0], s)
    y = APEX + up * ((s - top) / top) ** 2
    q = in_out_cubic((t - STILL) / (LEAP_AT - STILL)) * (1 - out_cubic((t - LEAP_AT) / 80))
    w, h = 2 * LAMP_R * (1 + 0.07 * q), 2 * LAMP_R * (1 - 0.11 * q)
    return x, y + (2 * LAMP_R - h) / 2 + 9 * dip(t), w, h


def strength_at(t):
    breath = 0.10 * in_out_cubic((t - STILL) / (LEAP_AT - STILL))
    return lerp(NIGHT - breath, LIT, in_out_cubic((t - LEAP_AT) / LEAP))


def disc(p, x, y, r, col):
    if r > 0.5:
        p.rect(x - r, y - r, 2 * r, 2 * r, r, (*col, 1))


def part(p, name, y, tint=1.0, a=1.0, cols=None):
    art = kit()[name]
    x0, x1 = cols or (0, W)
    tone = art[:, x0:x1].copy()
    tone[..., :3] *= tint
    p.tex(tone, x0, y, x1 - x0, art.shape[0], a=a)


# Quads for the lit word, and the order they go dark in: furthest from the perch first.
WORD_QUADS = [(c, a, b) for c, a, b in BOXES]
DARK_ORDER = {"n": 0, "u": 12, "v": 24, "o": 36, "ı": 48}


def scene(p, t, e=0.0, lamp=None):
    """The splash at `t`, `e` ms into the exit. `e` = 0 is the plain animation."""
    left = 1 - in_out_cubic(e / EXIT_DARK)
    lx, ly = (lamp or lamp_at(t))[:2]
    if t < LAND:
        # Night: rings of light seen only through the holes in a black plate.
        k = strength_at(t) * left
        q = GlPen()
        y, h = BAND
        q.rect(0, y, W, h, 0, (*(c * left for c in LIGHT[-1]), 1))
        for reach, tone in zip(reversed(REACH), reversed(LIGHT[:-1])):
            disc(q, lx, ly, reach * k, tone)
        p.px[y : y + h] = q.px[y : y + h]  # Painter::clip(BAND)
        part(p, "plate", y)
        return
    # Lit: the same word as a texture, so the sky can open behind it.
    for i, (reach, tone) in reversed(list(enumerate(SKY))):
        r = lerp(LAMP_R * 0.9, reach, span(t, LAND + i * OPEN_STEP, OPEN)) * left
        if not lamp or r > lamp[2]:  # never inside the lamp, which turns translucent as it leaves
            disc(p, lx, ly, r, rgb(tone))
    dawn = span(t, LAND, DAWN)
    part(p, "far", FAR[0] + 28 * (1 - dawn), dawn * left)
    part(p, "mid", MID[0] + 16 * (1 - dawn), dawn * left)
    for c, a, b in WORD_QUADS:
        fade = 1 - span(e, DARK_ORDER[c], 110)
        part(p, "word", BAND[0] + (9 * dip(t) if c == "ı" else 0), a=fade, cols=(a, b))
    part(p, "front", FRONT[0], left)
    p.px[HORIZON:] = 0  # Painter::clip(0, 0, W, HORIZON)


def draw_lamp(p, t, a=1.0):
    x, y, w, h = lamp_at(t)
    p.rect(x - w / 2, y - h / 2, w, h, min(w, h) / 2, (*FIRE, a))


def frame(t):
    p = GlPen()
    scene(p, min(t, END))
    draw_lamp(p, min(t, END))
    return p


def empty_home(p):
    brand.canvas(p, 0)
    brand.top_bar(p, 0)
    p.text("Loading popular titles\u2026", 960, 760, 36, SAND, 1, False)


def exit_frame(t, e, content=True):
    """`e` ms after release at `t`. The picture is frozen at `t`; only the light and the lamp move.

    Without `content` there is no card to fly to: the lamp goes out where it stands.
    """
    if e >= EXIT:
        p = GlPen()
        brand.home(p, 0, "Popular movies", "Popular series  ·  Down")
        return p
    t = min(t, END)
    if not content:
        p = GlPen()
        if e < EXIT_DARK:
            scene(p, t, e)
            draw_lamp(p, t, 1 - in_out_cubic(e / EXIT_DARK))
        else:
            empty_home(p.rgb(span(e, EXIT_DARK, EXIT_HOME)))
        return p
    x, y, w, h = lamp_at(t)
    bx, by, _, _ = lamp_at(t - 8)
    fly = in_out_cubic(e / EXIT_FLIGHT)
    # Carry the leap's own speed into the flight: the derivative of this at e = 0 is the lamp's velocity.
    carry = 120 * out_cubic(e / EXIT_FLIGHT)
    if t <= LEAP_AT or t >= LAND:
        carry = 0
    x, y = x + (x - bx) / 8 * carry, y + (y - by) / 8 * carry
    rect = [lerp(a, b, fly) for a, b in zip((x - w / 2, y - h / 2, w, h), CARD)]
    p = GlPen()
    if e < EXIT_DARK:
        scene(p, t, e, (rect[0] + rect[2] / 2, rect[1] + rect[3] / 2, max(rect[2:]) / 2))
    else:
        # Home leaves its own ring out until the lamp has become it.
        brand.home(p.rgb(span(e, EXIT_DARK, EXIT_HOME)), 0, "Popular movies", "Popular series  ·  Down", ring=False)
    r = lerp(min(w, h) / 2, 28, fly)
    drained = min(max((e - 60) / 140, 0), 1)
    p.rect(*rect, r, (*FIRE, 1 - drained))
    p.rring(*rect, r, 4, (*FIRE, drained))
    return p


def reduced_frame(e):
    """Reduced motion: the first frame, a fade to black, a fade up. The lamp does not travel."""
    p = GlPen()
    if e < 80:
        scene(p, 0)
        draw_lamp(p, 0)
        p.px *= 1 - e / 80  # Painter::rgb over the whole splash
    else:
        brand.home(p.rgb(min((e - 80) / 80, 1)), 0, "Popular movies", "Popular series  ·  Down")
    return p


# ---- output -----------------------------------------------------------------------------------------

KEYS = [
    ("splash-00-first", lambda: frame(0), "0 ms", "system splash = first app frame"),
    ("splash-01-crouch", lambda: frame(190), "190 ms", "the lamp crouches, its light draws in"),
    ("splash-02-leap", lambda: frame(330), "330 ms", "it leaps, and its light crosses the word"),
    ("splash-03-apex", lambda: frame(520), "520 ms", "over the top"),
    ("splash-04-perch", lambda: frame(680), "680 ms", "it lands as the dot of the i"),
    ("splash-05-valley-opens", lambda: frame(800), "800 ms", "the valley comes out of the dark"),
    ("splash-06-lit", lambda: frame(END), "1300 ms", "at rest, nothing draws"),
    ("splash-07-exit-gather", lambda: exit_frame(END, 90), "exit + 90 ms", "the light gathers back into the lamp"),
    ("splash-08-exit-flight", lambda: exit_frame(END, 220), "exit + 220 ms", "the lamp flies to the card"),
    ("splash-09-home", lambda: exit_frame(END, EXIT), "exit + 460 ms", "it is the focus ring"),
    ("splash-10-early-key", lambda: exit_frame(400, 0), "key at 400 ms", "mid-leap"),
    ("splash-11-early-exit", lambda: exit_frame(400, 90), "key + 90 ms", "the leap bends towards the card"),
]


def note(d, x, y, head, body):
    d.text((x, y), head, font=face(26, True), fill=tuple(round(c * 255) for c in FIRE), anchor="ls")
    d.text((x + face(26, True).getlength(head) + 14, y), body, font=face(22, False), fill=tuple(round(c * 255) for c in SAND), anchor="ls")


def storyboard(done):
    fw, fh, gap, left, top, head = 640, 360, 28, 48, 140, 72
    rows = [
        done[0:3],
        done[3:6],
        done[6:9],
        [done[9], done[10], done[11]],
    ]
    rows.append([("", exit_frame(400, 190).image(), "key + 190 ms", "same landing, no pause"), ("", exit_frame(END, 90, False).image(), "no titles + 90 ms", "the lamp goes out in place"), ("", exit_frame(END, 300, False).image(), "no titles + 300 ms", "the bar and the message light")])
    rows.append([("", reduced_frame(0).image(), "reduced", "the first frame holds, still"), ("", reduced_frame(40).image(), "reduced + 40 ms", "a fade, no travel"), ("", reduced_frame(120).image(), "reduced + 120 ms", "Home fades up")])
    im = Image.new("RGB", (left * 2 + 3 * fw + 2 * gap, top + len(rows) * (fh + head) + 10), "#0B0709")
    d = ImageDraw.Draw(im)
    d.text((left, 78), "Nuvio launch: the lamp climbs to the lookout", font=face(44, True), fill=tuple(round(c * 255) for c in CREAM), anchor="ls")
    for r, row in enumerate(rows):
        y = top + r * (fh + head)
        for c, (_, shot, when, what) in enumerate(row):
            x = left + c * (fw + gap)
            note(d, x, y + 28, when, what)
            im.paste(shot.resize((fw, fh), Image.LANCZOS), (x, y + 42))
            d.rectangle([x - 1, y + 41, x + fw, y + 42 + fh], outline=(44, 30, 36))
    return im


def png(im):
    buf = io.BytesIO()
    im.save(buf, "PNG", optimize=True)
    return buf.getvalue()


def outputs():
    done = [(name, make().image(), when, what) for name, make, when, what in KEYS]
    files = {OUT / "splash-kit.png": png(build_kit()), OUT / "splash-v2.png": png(done[0][1])}
    files |= {HERE / f"{name}.png": png(im) for name, im, _, _ in done}
    files[HERE / "splash-redesign-storyboard.png"] = png(storyboard(done))
    return files


def preview():
    ms = [round(i * 1000 / 60) for i in range(200)]
    shots = [frame(t) for t in ms if t <= END] + [frame(END)] * 6
    shots += [exit_frame(END, e) for e in ms if e < EXIT] + [exit_frame(END, EXIT)] * 30
    ims = [s.image().resize((960, 540), Image.LANCZOS) for s in shots]
    ims[0].save(HERE / "splash-redesign-preview.webp", save_all=True, append_images=ims[1:], duration=[17, 17, 16] * (len(ims) // 3) + [17] * (len(ims) % 3), loop=0, quality=88, method=4)


def check():
    bad = 0

    def say(ok, text):
        nonlocal bad
        bad += not ok
        print("ok " if ok else "BAD", text)

    first = np.asarray(frame(0).image(), np.int32)
    new, old = Image.open(OUT / "splash-v2.png"), Image.open(PKG / "splash.png")
    say(new.size == (W, H) == old.size and new.mode == old.mode, f"splash-v2.png {new.size} {new.mode}, pkg/splash.png {old.size} {old.mode}")
    say(np.array_equal(first, np.asarray(new, np.int32)), "first app frame equals splash-v2.png in every pixel")
    say(np.array_equal(first, np.asarray(frame(STILL).image(), np.int32)), f"nothing moves for the first {STILL} ms")
    a = np.asarray(frame(LAND - 1e-6).image(), np.int32)
    b = np.asarray(frame(LAND).image(), np.int32)
    say(np.abs(a - b).max() <= 2, f"night-to-lit switch differs by at most {np.abs(a - b).max()}/255")
    for t in (120, 300, 400, 600, 760, END):
        a, b = (np.asarray(p.image(), np.int32) for p in (frame(t), exit_frame(t, 0)))
        say(np.abs(a - b).max() <= 2, f"exit from {t} ms starts on the same picture ({np.abs(a - b).max()}/255)")
    ink = np.argwhere(first.max(2) > 12)
    (y0, x0), (y1, x1) = ink.min(0), ink.max(0)
    say(x0 >= 96 and y0 >= 54 and x1 < W - 96 and y1 < H - 54, f"first frame's ink x {x0}-{x1}, y {y0}-{y1}, inside the TV-safe margin")
    on = first.max(2) > 0
    print(f"    first frame lights {on.mean() * 100:.1f}% of pixels; lit frame {(np.asarray(frame(END).image()).max(2) > 0).mean() * 100:.1f}%")
    lin = lambda v: np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)
    lum = lambda c: float(lin(np.array(c)) @ [0.2126, 0.7152, 0.0722])
    for name, t in (("first", 0), ("lit", END)):
        im = np.asarray(frame(t).image(), float) / 255
        print(f"    mean luminance, {name}: {(lin(im) @ [0.2126, 0.7152, 0.0722]).mean() * 100:.2f}%")
    print("    contrast on black:", ", ".join(f"{(lum(c) + 0.05) / 0.05:.1f}" for c in LIGHT))
    print("    lamp", START, "->", PERCH, " word", [(ascii(c), a, b) for c, a, b in BOXES])
    print("    kit", Image.open(OUT / "splash-kit.png").size, kit_rows())
    return bad


def main():
    want = sys.argv[1:] or ["frames"]
    if "frames" in want:
        first, second = outputs(), None
        kit.cache_clear()
        second = outputs()
        for path, data in first.items():
            path.write_bytes(data)
            same = data == second[path]
            print("ok " if same else "BAD", f"{path.name:34} {len(data):8} B  {hashlib.sha256(data).hexdigest()[:16]}  {'identical twice' if same else 'NOT DETERMINISTIC'}")
    if "preview" in want:
        preview()
    sys.exit(1 if check() else 0)


if __name__ == "__main__":
    main()
