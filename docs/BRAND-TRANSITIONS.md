# Nuvio brand and transitions

Status: design, not yet implemented. Assets are final and ready to copy to `pkg/`. Nothing here has been run on the TV.

- Assets: `docs/mockups/brand/`
- Previews: `docs/mockups/brand-splash.png`, `brand-icon-sheet.png`, `brand-transitions-storyboard.png`
- Generator: `docs/mockups/make_brand_assets.py` (Pillow and numpy)

## 1. The idea

**One lamp, and it goes where you go.**

The mark is a lowercase n with a lamp standing in its doorway. Lamplight falls on the letter in hard steps: cream near the lamp, sand further out. In the splash the same light runs along the word, so `nuvio` goes dark letter by letter as it gets further from the lamp.

The lamp is Dusk Fire `#FFAA4C`, the colour the app already uses only for focus. That gives the transitions their one rule: **the lamp in the logo becomes the focus ring, and the focus ring is the only thing that travels between pages.** Everything else is lit or unlit.

The running UI still has no wordmark. The brand appears in the launcher, in the splash, and for the first quarter second of the app.

## 2. Icon

Drawn on an 80-unit grid, so 1 unit is 12.8 on the 1024 grid. At 80, 160, 320 and 400 px a unit is a whole number of pixels, so the stems are sharp. At 130 px it is 1.625, so their edges are anti-aliased.

| Part | 80 grid | 1024 grid | Colour |
|---|---|---|---|
| Ground | 0, 0, 80 x 80 | 0, 0, 1024 x 1024 | `#000000` |
| Mark box | 15, 17, 50 x 46 | 192, 217.6, 640 x 588.8 | |
| Stem | 15, 17, 11 x 46, r 5.5 | 192, 217.6, 140.8 x 588.8, r 70.4 | light |
| Arch (upper half ring) | centre 40, 42, r 25 / 14 | centre 512, 537.6, r 320 / 179.2 | light |
| Right leg | 54, 36.5, 11 x 26.5, r 5.5 | 691.2, 467.2, 140.8 x 339.2, r 70.4 | light |
| Lamp | centre 40, 53, r 10 | centre 512, 678.4, r 128 | `#FFAA4C` |

Light, measured from the lamp's centre:

| Within | 1024 grid | Splash px | Colour |
|---|---|---|---|
| 29 units | 371.2 | 116 | `#FFF3E2` |
| 44 | 563.2 | 176 | `#EAD7C2` |
| 70 | | 280 | `#C6B19E` |
| 102 | | 408 | `#967F6E` |
| 150 | | 600 | `#6A554A` |
| beyond | | | `#43342E` |

The icon only reaches the first two. The steps are flat colours with anti-aliased edges, so there is no gradient to band.

**Masks.** All ink fits a centred circle of 79% of the icon's width, so circle, squircle and rounded-square masks at 80% or larger clear it. The ground is full bleed black; do not round the corners in the file.

**Do not** add a glow, outline the n, put it on a coloured tile, recolour the lamp, or use the mark as a loading spinner.

## 3. Splash, 1920 x 1080

> **Superseded by [`SPLASH-REDESIGN.md`](SPLASH-REDESIGN.md)**, which has the new picture, animation and `splash.png`. Kept for history, and because it describes what ships until that is implemented.

- Ground `#000000` everywhere. No vignette or texture.
- 1 unit is 4 px. The n's box is 543, 448, 200 x 184. The lamp is a disc centred at 643, 592, r 40.
- `u v ı o` are National Park Bold, x-height matched to the n (em 340.7 px). Ink gaps before each letter, in em: 0.084, 0.060, 0.066, 0.084. The i has no dot, because the lamp is the only dot.
- The word spans x 543 to 1378 and y 448 to 634, optically centred as a whole. That is well inside a 5% TV-safe margin (96, 54).

The last letter is deliberately dim, about 1.8:1 against black. If it disappears on the TV in a bright room, lift the last two entries of `LIGHT` in the generator and rerun. Nothing else depends on them.

## 4. Files

| File | Size | Use |
|---|---|---|
| `icon.png` | 80 x 80 | launcher, `appinfo.json` icon |
| `largeIcon.png` | 130 x 130 | launcher, `appinfo.json` largeIcon |
| `icon160.png`, `icon320.png`, `icon400.png` | as named | in `pkg/`, but not referenced by `appinfo.json` and not packaged by `xtask` `keep()` |
| `splash.png` | 1920 x 1080 | system splash, and the app's own first frame |
| `icon-master.png`, `icon-master.svg` | 1024 | source, do not ship |

All shipped files are opaque RGB, matching the size and mode of the ones they replace. `appinfo.json` needs no change: `iconColor` is already `#000000` and `splashBackground` is already `splash.png`.

```
python docs/mockups/make_brand_assets.py           # everything, then the checks
python docs/mockups/make_brand_assets.py assets    # only brand/
python docs/mockups/make_brand_assets.py check     # sizes against pkg/, and the splash rebuilt from app quads
```

## 5. Motion tokens

All times in ms. Put these in a new `app/src/motion.rs`.

| Token | Value | Used for |
|---|---|---|
| `LEAVE` | 90 | Fire fill draining out of a pill or button |
| `STEP` | 160 | one place left or right, one row up or down, picker |
| `PAGE` | 200 | a piece of a page being lit |
| `FLIGHT` | 240 | the lamp travelling between pages |
| `DEVELOP` | 300 | a backdrop appearing |
| `DIM` | 170 | lights down before a film |
| `LAUNCH` | 360 | the lamp leaving the splash |
| `RISE` | 28 px | the only slide distance for content |
| `FALLOFF` | distance / 16 px, at most 90 | delay before light reaches something |

Curves:

```rust
pub fn out_cubic(t: f32) -> f32 { let u = 1.0 - t.clamp(0.0, 1.0); 1.0 - u * u * u }
pub fn in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}
```

`out_cubic` is used everywhere except the launch flight, which uses `in_out_cubic`. The backdrop keeps its existing smoothstep `ease` (`lamplight.rs:121`).

**Light falloff.** An element centred at `(x, y)` starts lighting `hypot(x - lamp.x, y - lamp.y) / 16` ms after the page changes, capped at 90, and takes `PAGE` to reach full alpha. So every page change has finished within 290 ms, or 360 ms where a backdrop also develops.

### Rules

1. **Input is never blocked.** The page and focus change on the key press, as now. Any later key press jumps the running transition to its end.
2. **The old page is cut, not cross-faded.** Only the chosen poster lingers, for 120 ms. The new page fades up from the canvas.
3. **The ring stays at full alpha.** `rring` multiplies its alpha twice, so a fading ring looks thin. Move it, don't fade it.
4. **Focus moves inside a page stay instant.** The lamp flies only when the page changes.
5. **The top bar does not move or fade** after launch.
6. **The clock starts on the first drawn frame**, not on the key press. A slow first frame then delays the transition instead of skipping its start.

## 6. Transitions

Lamp targets, with corner radius:

| Page | Rect | r |
|---|---|---|
| Home card | 96, 672, 720 x 324 | 28 |
| Movies, Series poster | 96 + 252 col, 256 + 394 row, 216 x 324 | 22 |
| Detail, Play | 136, 930, 196 x 64 | 32 |
| Search, field (TV keyboard up) | 96, 140, 1728 x 84 | 42 |
| Search, result card | 96, 250, 720 x 324 | 28 |
| Library row | 96, 256 + 92 slot, 1728 x 80 | 24 |
| Library, signed out | 96, 256, 560 x 84 | 42 |
| Settings row | 96, 416 + 88 i, 1728 x 76 | 24 |
| TorBox row | 96, 652 + 88 i, 720 x 76 | 24 |
| Top bar pill | from `top_bar`, y 56, h 40 | 20 |

On Detail, use the focused source or episode if the sheet reopens on one.

### 6.1 System splash to Home

> **Superseded by [`SPLASH-REDESIGN.md`](SPLASH-REDESIGN.md)**, sections 2, 3 and 5. The hold conditions and the 1500 ms limit carry over; the hold is now animated and the release takes 460 ms.

webOS shows `splash.png` until the app commits its first buffer. That first buffer must be the same picture.

**Hold.** Draw the splash once from the word texture and the lamp disc, then draw nothing until one of these:

- Home has items, and the focused title's poster and backdrop are uploaded
- Home reports an error
- 1500 ms have passed
- any key is pressed

There is no minimum. If Home is ready at once, the splash leaves at once.

**Release.**

| From | For | What |
|---|---|---|
| 0, 30, 60, 90, 120 | 110 each | o, ı, v, u, n fade out, furthest from the lamp first |
| 120 | 360 | lamp goes from disc (603, 552, 80 x 80, r 40) to the Home card |
| 120 | 200 | its Fire fill drains, leaving a 4 px ring |
| 240 | 300 | Home's canvas and backdrop come up through `Painter::rgb` |
| 300 | 200 | top bar |
| 300 + falloff | 200 | card, posters, hint |

Finished at 590 ms.

If the hold ends with no titles, there is no card to fly to. Fade the lamp out with the n, and light the bar and the message.

### 6.2 Between pages

| Change | Lamp | Content |
|---|---|---|
| Top bar to any section | pill to that page's target, fill drains over `LEAVE` | lit outward from the pill |
| Home card to Detail | card to Play | backdrop stays put, sheet rises `RISE` over `PAGE`, chosen poster fades over 120 |
| Poster to Detail | poster to Play | same, and the backdrop develops from 60 ms |
| Search result to Detail | result card to Play | same as a poster |
| Back from Detail | Play to where you came from | your poster is lit at once, the rest outward from it, no slide |
| Settings to TorBox, Library to TorBox | row to first row | card and rows rise `RISE` over `PAGE` |
| Back from TorBox, or to Home | row to target | lit outward from the target, no slide |

Going deeper rises. Going back never slides.

**Home and Detail must crop the backdrop alike.** The original proposal (v 0.10 to 0.578 over 624 px;
Detail 0.08 to 0.524 over 564 px) stretched faces ~20% too tall. Implemented 2026-12-26 in the Detail
redesign: Home `[0.0, 0.040, 1.0, 0.6178]` over 624 px and Detail `[0.0, 0.040, 1.0, 0.5585]` over
560 px. Both screens changed together so the picture does not jump; see `docs/DETAIL-REDESIGN.md` 3.1.

**Data that arrives late.** Movies, Series and Detail load over the network.

- Grid: if titles land after the page change, start their falloff at landing. Until then the lamp waits at slot 0.
- Detail: `draw_detail` draws no sheet until the metadata arrives. Keep the chosen `MetaPreview` in `DetailState` and draw the sheet from it straight away: title, year, synopsis, Play. Runtime, cast and sources then fade in over `STEP` in their final places.
- Backdrop: it develops from the moment its texture is uploaded, not from the page change.

**Page colour.** Glass and canvas tint currently change in one frame. Ease the tint from old to new over `DEVELOP` in `set_accent`. Fire does not change.

### 6.3 Inside Home

- **Right:** the strip starts 252 px to the right and slides to rest over `STEP`. The card's poster and text fade in over 120.
- **Left:** the strip starts 252 px to the left. The first poster fades in place instead of sliding, so nothing passes under the glass card. Draw one extra poster at the right-hand end.
- **Up, Down:** the new row's label, card and strip start `RISE` px below (Down) or above (Up) and settle over `STEP`. The ring does not move.
- **Held key:** each repeat, every 90 ms, restarts the slide from its current offset, never from a full step.
- The backdrop follows after focus has rested 300 ms, as it does today.

### 6.4 Playback

- **Lights down:** before `play_in_window` takes the surface, fade the whole page to black over `DIM`. The film then starts from black.
- **Lights up:** after it returns, bring the page back over `PAGE`.
- **Controls in:** alpha 0 to 1 and 20 px up over 180. The scrim fades but does not move.
- **Controls out:** alpha 1 to 0 over 140, no slide. Stop and Back clear at once.
- **Peek, Scrub, Full, Settled:** switch at once when controls are already up.
- **Picker:** alpha and 16 px up over `STEP`; out over `LEAVE`.
- Pressing a key while controls are fading out turns the fade around from its current alpha.

## 7. What the code does today

Three things differ from what the UI is assumed to do:

- **Home's strip does not slide.** `State::animating` (`lamplight.rs:1222`) redraws for 180 ms after a move, but `draw` applies no offset.
- **Playback controls do not fade.** `anim_until` in `controls.rs` redraws for 140 to 220 ms, but `draw_controls` applies no alpha. Hiding is one `ClearOnce` frame.
- **Only Home handles `Tick`.** On other pages it falls through to `Handled::No` in `NuvioScreen::step`, so nothing there can animate yet.

The redraw timers are already paid for; the movement is what is missing.

## 8. Implementation

In this order. Each step works alone.

**1. Assets.** Copy the six PNGs over `pkg/`.

**2. `app/src/motion.rs`.** Tokens, curves and this:

```rust
pub type Lamp = (Rect, f32); // rect, radius

pub struct Motion {
    page: Page,
    start: Option<u32>,   // set by the first drawn frame
    from: Option<Lamp>,
    from_fill: bool,      // left a Fire pill or button, not a ring
    pub last: Option<Lamp>,
    settling: bool,       // owes one final resting frame
}
```

**3. `screen.rs`, `draw` (line 1238).** Detect the page change here, not at each `open_*` call. If `page != motion.page`, begin a transition from `motion.last`. Resolve the target from the current focus on every frame, because focus is reconciled after `step` and data may land mid-flight. Draw the page with its own ring suppressed, then the lamp on top. Store the target in `motion.last`.

**4. `screen.rs`, `step` (line 749).**
- Record `t.ms` from `Tick` on every page. `State::now_ms` only advances on Home.
- While a transition runs, and for one frame after it, call `self.invalidate(fx)`.
- On a key `Down` or `Repeat`, finish the running transition before handling the key. Ignore `Up`, or releasing OK would cancel the transition it started.

**5. `lamplight.rs`.** Each `draw_*` takes a `light: impl Fn(f32, f32) -> f32` and wraps each poster, card or row in `p.alpha(light(cx, cy))`. At rest it returns 1.0.
- `draw` (2717): strip offset, row offset and card alpha from `focus_changed_ms`, plus the direction of the last move.
- `draw_backdrop` (4288) and the hero in `draw_detail` (3291): shared crop, and a develop alpha for Detail.
- `top_bar` (1427): expose the pill rects.
- `draw_search` (2855): with the TV keyboard up, ring the field in Fire at 4 px. Today it is cream at rest, so the lamp would vanish on arrival.
- `upload_pending` (1294): see section 9.

**6. Splash in the app.** In `lamplight::init`, decode `in_app_dir("splash.png")` with the `image` crate (PNG is already enabled), crop to 543, 446, 835 x 190, upload with `upload_nearest`, and free the pixels. The crop is 635 KB as RGBA. Drop the texture after the release. Draw these seven quads 1:1, each with its letter's alpha:

| Letter | Rect |
|---|---|
| n | 543, 446, 200 x 104 |
| n | 543, 550, 58 x 86 |
| n | 685, 550, 58 x 86 |
| u | 771, 446, 161 x 190 |
| v | 952, 446, 158 x 190 |
| ı | 1131, 446, 47 x 190 |
| o | 1205, 446, 173 x 190 |

They leave out the lamp. Draw that with `p.rect(Rect::new(603, 552, 80, 80), 40.0, FIRE, FIRE, 0.0)`. The generator rebuilds the splash this way and compares it with `splash.png`: no pixel differs in its stand-in painter. The GPU's edge pixels on the disc may differ slightly.

If the file is missing or fails to decode, skip straight to Home.

**7. `wayland.rs`, around `play_in_window` (line 207).** `nuvio_ui::output_gain(gain, || paint(...))` already dims every primitive on the thread, so no screen needs to know. Loop for `DIM`: call `d.store_changed` to force a frame, paint at the falling gain, swap. Do the reverse after it returns.

**8. `controls.rs` and `s2.rs`.** Give `Overlay` a fade (`from`, `to`, `start`) and remember the last visible mode. While fading out, `tick` returns `Frame::Draw` with that mode; `ClearOnce` follows at zero. Add `alpha` and `rise` to `ControlsView` and apply them in `draw_controls` (1975). `s2.rs` needs no change: once `stop_sent` is true it already clears instead of drawing.

## 9. Cost

A frame at 60 fps has 16.7 ms. These are screenfuls of blended pixels, added up from the rectangles in the code. They are not measurements.

| Page at rest | Screenfuls |
|---|---|
| Movies, Series | about 1.6 |
| Home | about 2.4 |
| Detail | about 3.1 |

A transition frame costs the new page plus one ring, at most 0.11 more. Cross-fading Home into Detail would cost about 5.5, which is why the old page is cut.

Two things can still drop frames:

- **Texture uploads.** `upload_pending` uploads everything waiting in one frame, and a backdrop is 2 MB. Skip it while a transition runs. Afterwards allow one backdrop or two titles' posters per frame, and keep invalidating until the queue is empty. The splash hold is the exception: upload freely, since nothing is moving.
- **First use of text.** A new page rasterises its strings on its first frame. During the splash hold, walk Home once with `Painter::recording()` so its text is ready.

Measure on the TV before tuning. If a transition misses frames, drop the falloff first (light everything together), then the slides. Keep the lamp's flight.

**Reduced motion.** One switch: no flight, no slide, no falloff. Pages fade up over 120 and the lamp appears in place.

### Never animate

- blur, shadow size, or anything needing a new shader or full-screen pass
- textures re-uploaded per frame
- text size (it rasterises again at each size)
- poster scale on focus
- anything at rest: no breathing ring, no drifting backdrop, no pulsing lamp. An idle screen draws no frames, as now. The playback loading sweep is the one exception.

## 10. Check on the TV

1. **The handoff.** Look for a jump, flash or size change when the app's first frame replaces the system splash. webOS may scale or fade the splash itself.
2. The icon in the launcher, at its real size and beside its neighbours.
3. Whether the o in the splash is visible in daylight.
4. Launch with the network off: Home should appear by 1.5 s with its message.
5. Hold Right on Home, then press Back halfway through opening a title. The ring must always land on the real focus.
6. Frame times for Home to Detail, the heaviest change.
