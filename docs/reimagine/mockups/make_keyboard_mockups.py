"""Renders the keyboard mockups for docs/reimagine/KEYBOARD-REDESIGN.md.

    python docs/reimagine/mockups/make_keyboard_mockups.py

Writes keyboard-redesign.png, keyboard-redesign-results.png, keyboard-redesign-states.png and
keyboard-redesign-before-after.png next to this file, then prints the geometry and contrast checks.
Palette, fonts, artwork and helpers come from make_reimagine_mockups.py. Same inputs, same bytes.
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_reimagine_mockups as r  # noqa: E402
from make_reimagine_mockups import COL, CREAM, FIRE, GROUND, H, INK, L, R, RIM, SAND, W, rgba  # noqa: E402

# ---- the redesign: every number the Rust code needs --------------------------------------------------

PANE = (96, 140, 720, 892)
INSET = 30
FIELD = (126, 170, 660, 84)
KEY_X, KEY_Y, KEY_W, KEY_H, KEY_GAP = 126, 286, 100, 92, 12
KEY_R, FIELD_R, PANE_R = 20, 20, 28
LETTER, WORD, QUERY = 36, 28, 42
RESULT_X = L + 3 * COL

# ---- what the simulator draws now (lamplight.rs draw_search, 31 December 2026) -------------------------

OLD = {"pane": (96, 138, 720, 872), "field": (124, 158, 664, 86), "key": (124, 284, 100, 84), "gap": (13, 16), "text": (34, 25)}
NEW = {"pane": PANE, "field": FIELD, "key": (KEY_X, KEY_Y, KEY_W, KEY_H), "gap": (KEY_GAP, KEY_GAP), "text": (LETTER, WORD)}

LABELS = [*r.KEYS, "Space", "Delete", "Clear"]


def key_rect(i, spec=NEW):
    x, y, w, h = spec["key"]
    gx, gy = spec["gap"]
    row, col, span = (i // 6, i % 6, 1) if i < 36 else (6, (i - 36) * 2, 2)
    return x + col * (w + gx), y + row * (h + gy), w * span + gx * (span - 1), h


def key(p, box, label, state="rest", size=LETTER):
    x, y, w, h = box
    fill = {"rest": rgba(RIM, 0.10), "focus": rgba(FIRE), "press": rgba(CREAM), "kept": rgba(RIM, 0.22)}[state]
    p.rect(x, y, w, h, KEY_R, fill)
    if state == "kept":
        p.ring(x, y, w, h, KEY_R, 3, rgba(CREAM))
    p.text(label, x + w / 2, y + h / 2, size, rgba(INK if state in ("focus", "press") else CREAM), True, 1)


def keyboard(p, query, focus=None, state="focus"):
    r.glass(p, *PANE, PANE_R, FIRE, tinted=False)
    x, y, w, h = FIELD
    p.rect(x, y, w, h, FIELD_R, rgba(GROUND, 0.55))
    if query:
        tw = p.text(query, x + 26, y + h / 2, QUERY, rgba(CREAM))
        p.rect(x + 32 + tw, y + 20, 3, h - 40, 1.5, rgba(CREAM))
    else:
        p.text("Search movies and series", x + 26, y + h / 2, 34, rgba(SAND), False)
    for i, label in enumerate(LABELS):
        key(p, key_rect(i), label, state if label == focus else "rest", LETTER if i < 36 else WORD)


def screen(p, focus, state, chosen, result=0):
    t = r.FOUND[result]
    r.stage(p, t["id"], r.BROWSE_RAMP, 0)
    p.rect(0, 0, 720, 372, 0, rgba(GROUND, 0.9))
    p.grad4(720, 0, 1000, 372, rgba(GROUND, 0.9), rgba(GROUND, 0), rgba(GROUND, 0.9), rgba(GROUND, 0))
    r.top_bar(p, 4)
    keyboard(p, "BLA", focus, state)
    r.header(p, t, RESULT_X, width=R - RESULT_X)
    p.text("8 results", RESULT_X, r.CHIPS_Y, 26, rgba(SAND), False)
    r.grid(p, r.FOUND, result, RESULT_X, 4, chosen=chosen)


def typing(p):
    screen(p, "D", "focus", True)


def in_results(p):
    """The remote went right from F. The cream key is where Left comes back to."""
    screen(p, "F", "kept", False, 1)


def states(p):
    r.canvas(p)
    p.text("Key states", L, 110, 50, rgba(CREAM))
    p.text("100 x 92 and 212 x 92, corner 20. Labels 36 and 28 bold. Nothing grows, glows or moves.", L, 164, 26, rgba(SAND), False)
    rows = (
        ("rest", "Resting", "Rim colour at 10%, CREAM label. No outline."),
        ("focus", "Focused", "Solid Fire, INK label. In the same frame as the press. No outline."),
        ("press", "Pressed", "Solid CREAM for 90 ms after OK, then Fire again."),
        ("kept", "Kept", "Remote is in the results. Rim at 22%, 3 px CREAM ring inside. Left returns here."),
    )
    r.glass(p, L, 210, 1728, 4 * 122 + 48, PANE_R, FIRE, tinted=False)
    for n, (state, name, about) in enumerate(rows):
        y = 234 + n * 122 + 15
        key(p, (L + INSET, y, 100, 92), "K", state)
        key(p, (L + INSET + 112, y, 212, 92), "Delete", state, WORD)
        p.text(name, 500, y + 30, 30, rgba(CREAM))
        p.text(about, 500, y + 66, 26, rgba(SAND), False)
    notes = (
        ("Right from F, L, R, X, 3, 9 or Clear", "goes to the result with the cream ring"),
        ("Left from the first result column, or Back", "goes to the kept key"),
        ("Up from the first row of keys", "goes to the top bar"),
        ("Down from A or B, C or D, E or F columns", "ends on Space, Delete, Clear"),
    )
    for n, (when, then) in enumerate(notes):
        w = p.text(when, L, 800 + n * 52, 28, rgba(CREAM))
        p.text(then, L + w + 16, 800 + n * 52, 28, rgba(SAND), False)


def frame(p, dx, spec, title, notes):
    """The pane at real size with its four insets in Fire."""
    x, y, w, h = spec["pane"]
    r.glass(p, x + dx, y, w, h, 28, FIRE, tinted=False)
    fx, fy, fw, fh = spec["field"]
    p.rect(fx + dx, fy, fw, fh, 20, rgba(GROUND, 0.55))
    p.text("BLA", fx + dx + 26, fy + fh / 2, 40, rgba(CREAM))
    for i, label in enumerate(LABELS):
        kx, ky, kw, kh = key_rect(i, spec)
        key(p, (kx + dx, ky, kw, kh), "Del" if spec is OLD and label == "Delete" else label, "rest", spec["text"][i > 35])
    lx, _, lw, _ = key_rect(35, spec)
    _, ly, _, lh = key_rect(38, spec)
    p.rect(x + dx, y + h - 6, w, 0.01, 0, rgba(FIRE, 0))
    bars = ((x + dx, 332, fx - x, 6), (lx + lw + dx, 332, x + w - lx - lw, 6), (456 + dx, y, 6, fy - y), (456 + dx, ly + lh, 6, y + h - ly - lh))
    for b in bars:
        p.rect(*b, 0, rgba(FIRE))
    p.text(title, x + dx, 84, 38, rgba(CREAM))
    for n, s in enumerate(notes):
        p.text(s, x + dx + 20 + p_width(title), 72 + n * 30, 24, rgba(SAND), False)


def p_width(s):
    return r.text_w(s, 38)


def before_after(p):
    r.canvas(p)
    frame(p, 0, OLD, "Now", ("Insets: left 28, right 27, top 20, bottom 42", "Gaps: 13 across, 16 down"))
    frame(p, 1008, NEW, "New", ("Insets: 30 on all four sides", "Gaps: 12 across, 12 down"))


OUT = {
    "keyboard-redesign": typing,
    "keyboard-redesign-results": in_results,
    "keyboard-redesign-states": states,
    "keyboard-redesign-before-after": before_after,
}


def insets(spec):
    x, y, w, h = spec["pane"]
    fx, fy, fw, _ = spec["field"]
    kx, _, kw, _ = key_rect(35, spec)
    ax, ay, aw, ah = key_rect(38, spec)
    return {"left": spec["key"][0] - x, "right": x + w - kx - kw, "action right": x + w - ax - aw,
            "field left": fx - x, "field right": x + w - fx - fw, "top": fy - y, "bottom": y + h - ay - ah}


def ratio(ink, back):
    a, b = (float(r.kit.luminance(np.array(c[:3], np.float32))) for c in (ink, back))
    return (max(a, b) + 0.05) / (min(a, b) + 0.05)


if __name__ == "__main__":
    for name, draw in OUT.items():
        page = r.Page()
        draw(page)
        Image.fromarray((np.clip(page.px[..., :3], 0, 1) * 255 + 0.5).astype(np.uint8)).save(r.OUT / f"{name}.png", optimize=True)
        r.bounds(name, page)
    print("  now", insets(OLD))
    print("  new", insets(NEW))
    assert set(insets(NEW).values()) == {INSET}
    assert PANE[1] + PANE[3] == r.ROW2 + r.PH, "the pane and the second row of posters end on the same line"
    assert RESULT_X - PANE[0] - PANE[2] == r.GAP
    page = r.Page(with_text=False)
    typing(page)
    x, y, _, _ = key_rect(0)
    rest = page.px[y + 8, x + 30]
    pane = page.px[y + 46, x - 12]
    print(f"  letter on key {ratio(CREAM, rest):.1f}, letter on focused key {ratio(INK, FIRE):.1f}, focused key against pane {ratio(FIRE, pane):.1f}")
    print(f"  filled {page.filled / 1e6:.2f} M pixels")
