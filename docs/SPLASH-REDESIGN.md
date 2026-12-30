# Launch splash: the lamp climbs to the lookout

Status: implemented in `app/src/lamplight.rs` (host-simulator verified; not yet run on the TV). Replaces sections 3 and 6.1 of `BRAND-TRANSITIONS.md`. The icon, the motion tokens and every other transition stay as they are.

Decisions taken on implementation (2026-12-30): a fast launch **waits for the lamp to land** (680 ms) before Home replaces it, so the leap always completes; the **first key press only ends the splash** and is never passed to Home (a second press during the exit is also swallowed); a backdrop upload is held back between 200 and 680 ms so it cannot hitch the leap.

Host verification: first app frame matches `splash-v2.png` (max diff 1–2 levels on a few anti-aliased pixels, mean 0.0025), the lit rest frame matches `splash-06-lit.png` (max 19, 3422 px >8), pressing Return during the splash returns to Home with no Detail page.

- Storyboard: `docs/mockups/splash-redesign-storyboard.png`
- In motion, 60 fps: `docs/mockups/splash-redesign-preview.webp` (open it in a browser)
- Keyframes: `docs/mockups/splash-00-first.png` to `splash-11-early-exit.png`
- To ship: `docs/mockups/brand/splash-v2.png` (becomes `pkg/splash.png`) and `docs/mockups/brand/splash-kit.png` (new, the app's art)
- Generator: `docs/mockups/make_splash_redesign.py`

## 1. The idea

**The lamp leaves the doorway, climbs to the top of the word and lights the valley.**

At night, `nuvio` stands on a hill with the lamp glowing in the doorway of the n. The i has no dot. The lamp crouches, leaps over the word, and lands on the i as its dot. While it is in the air its light really does travel: hard-edged rings of cream, sand and brown slide across the letters beneath it. When it lands, the sky opens behind it in flat dusk rings, and two ridges and a line of pines come out of the dark.

Then the light gathers back into the lamp, and the lamp flies down to become Home's focus ring. The brand rule still holds: one lamp, and it goes where you go.

It is one gesture with a reason for every part. The missing dot sets up the landing, and the landing causes the light.

## 2. Timeline

`t` is ms on the splash clock (section 5). Positions are lamp centres.

| t | What | Curve |
|---|---|---|
| 0 to 80 | Nothing moves. Covers the swap from the system splash. | |
| 80 to 200 | Crouch: lamp 7% wider and 11% flatter, base still on the hill. Light strength 0.80 to 0.70. | `in_out_cubic` |
| 200 to 680 | Leap: (563, 636) over y 236 to (1202, 392). The crouch releases over the first 80 ms. | x linear, y a parabola |
| 200 to 680 | Light strength 0.70 to 2.20 | `in_out_cubic` |
| 680 | Lands as the dot. The plate is swapped for the lit word, with no visible change. | |
| 680 to 900 | Lamp and i dip 9 px and come back | `sin(πs)(1−s)/0.58` |
| 680 + 45i, for 420 | Sky ring i (0 to 4) opens from behind the lamp, r 45 to full | `out_cubic` |
| 680 to 1040 | Ridges come up from black while rising 28 px (far) and 16 px (mid) | `out_cubic` |
| 1280 | Last ring is full | |
| 1300 on | At rest. No more frames are drawn. | |

The leap, with `s = (t − 200) / 480`:

```
x = 563 + 639 s
y = 236 + 400 ((s − 0.6156) / 0.6156)²        0.6156 = √400 / (√400 + √156)
```

### If Home is still loading at 1300 ms

The lit picture simply stays, undrawn, until Home is ready or the existing 1500 ms limit passes. That is 200 ms at most, so there is no idle loop and no OLED burn-in concern. Do not add a pulse, flicker or spinner.

## 3. Leaving

The splash leaves on any of these, at any `t`:

- the focused title's poster is uploaded, as today
- Home reports an error
- 1500 ms have passed
- a key is pressed

**The picture freezes at `t`. Only the light and the lamp move.** That is what makes every exit look intended: there is always exactly one lamp, always lit, and it always goes to the same place. `e` is ms since the release.

| e | What | Curve |
|---|---|---|
| 0 to 160 | The light gathers: ring radii, ridges and hill line all scale by `left`, 1 to 0 | `1 − in_out_cubic` |
| 0, 12, 24, 36, 48, for 110 | Only if lit (`t` ≥ 680): n, u, v, o, ı fade, furthest from the lamp first | `out_cubic` |
| 0 to 360 | Lamp goes from its current rect to the Home card (96, 672, 720 x 324), radius to 28 | `in_out_cubic` |
| 60 to 200 | Fire fill drains to a 4 px ring | linear |
| 160 to 460 | Home fades up from black, including the top bar, without its own ring | `out_cubic` |
| 460 | Home draws normally. Its ring replaces the lamp in the same place. | |

**Mid-leap.** The lamp keeps its speed and bends towards the card instead of stopping dead. Before mixing towards the card, add `v * 120 * out_cubic(e / 360)` to its position, where `v` is its speed in px/ms, `(lamp(t) − lamp(t − 8)) / 8`. Use it only for 200 < `t` < 680. See `splash-11-early-exit.png`.

**No titles** (error, or the time limit with nothing loaded). There is no card to fly to, so the lamp fades where it stands over the same 160 ms. Then the bar and the message light.

**Focus on the top bar** (Up was the key pressed). Fly to the Home pill, radius 20, and keep the fill. Work out the target from the focus on each frame.

**Longest case:** 1500 + 460 = 1960 ms. **A key at 400 ms:** Home is complete at 860 ms.

### Reduced motion

Hold the first frame, still. On release, dim it to black over 80 ms, then bring Home up over 80 ms, both linear. The lamp does not travel and the valley never opens. Today's splash ignores the reduced-motion setting.

### Flashing

Nothing flashes. Average luminance goes from 1.9% on the first frame to 5.2% fully lit, once, then back down.

## 4. Picture

1920 x 1080, ground `#000000`. All shapes are flat; the only soft edges are anti-aliasing, and the hill line thinning out towards the screen edges.

### Word and lamp

| Part | Geometry |
|---|---|
| n | 438, 464, 250 x 230. The icon's n at 5 px per unit (was 4). |
| u, v, ı, o | x 723 to 924, 949 to 1146, 1173 to 1231, 1266 to 1482. National Park Bold, em 425.9 px, existing letter gaps. |
| Lamp | disc r 50, `#FFAA4C` |
| Hill line | 3 px, 72% strength, along y ≈ 685, rising at both edges. Gone within 96 px of either side. |
| Hill | black. Hides the feet of the letters, so they stand on it. |
| Pines | ten, black. One stands in front of the u and is visible from the first frame. |

First-frame ink spans x 139 to 1756 and y 464 to 693, inside the 96 px margin. At rest the sky, ridges and outer pines run off the edges on purpose; nothing there needs to be read.

### Light on the word

Rings centred on the lamp. Multiply the radius by the light strength.

| Within | Colour | Contrast on black |
|---|---|---|
| 145 | `#FFF3E2` | 19.2 |
| 220 | `#EAD7C2` | 15.0 |
| 350 | `#C6B19E` | 10.2 |
| 510 | `#967F6E` | 5.6 |
| 750 | `#6A554A` | 3.0 |
| beyond | `#43342E` | 1.8 |

The o is meant to be dim at first. It is fully lit by 680 ms.

### Valley

Sky rings around (1202, 392). Draw the largest first.

| i | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| r | 150 | 290 | 480 | 730 | 1060 |
| Colour | `#7A3340` | `#582634` | `#3A1A29` | `#23111D` | `#130A12` |

These are dusk plums, not Fire. The lamp stays the only orange shape; the ridges carry thin ember rims, `#D0744A` at the brightest. The ridge colours are baked into the kit and listed at the top of the generator.

## 5. Implementation

### Files

1. Copy `brand/splash-v2.png` to `pkg/splash.png`. Same size and mode (RGB), so `appinfo.json` does not change.
2. Copy `brand/splash-kit.png` to `pkg/`. Add `"splash-kit.png"` to `keep()` (`xtask/src/ipk.rs:172`) and to the `scp` line (`xtask/src/main.rs:205`). **Without this the packaged app silently has no splash.**

The app stops reading `splash.png`. Only webOS uses it.

### The kit

One 1920 x 972 straight-alpha texture. Upload it with `upload_linear`, because the ridges and the i move by fractions of a pixel. `tex_uv` takes `[x, y, w, h]` as fractions of the texture, not two corners.

| Part | Kit y | Height | Screen y | Holds |
|---|---|---|---|---|
| plate | 0 | 250 | 460 | black, with the word and the hill line cut out |
| word | 252 | 250 | 460 | the word as lit from the i |
| far | 504 | 116 | 548 | far ridge |
| mid | 622 | 106 | 604 | mid ridge |
| front | 730 | 240 | 470 | hill, pines and lit line |

### How the light moves without a shader

**Night, `t` < 680.** Draw the light first, then cover it with a black plate that has the word cut out of it:

1. Black, full screen.
2. `clip(0, 460, 1920, 250)`. Fill it with `#43342E`, then five discs centred on the lamp, largest first. `clip_clear`.
3. Plate.
4. Lamp.

**Lit, `t` ≥ 680.** The plate would hide the sky, so use the ready-lit word:

1. Black, full screen.
2. `clip(0, 0, 1920, 710)`. Sky discs, far, mid, then the word as five quads (one per letter, at the x ranges above; the ı moves with the dip), then front. `clip_clear`.
3. Lamp.

At 680 ms the two agree to within 2/255.

On exit, multiply disc radii by `left` and pass `left` as the RGB of the tint for far, mid and front. At night, multiply the `#43342E` fill by it too. Skip any sky disc smaller than half the lamp's longer side, or it shows through the draining lamp.

### `lamplight.rs`

| Today | Change |
|---|---|
| `SPLASH_TEX: OnceLock` (4030) | Replace with a `splash_tex` field on `State`. Free it with `delete_tex` when the splash ends; today it is never freed. |
| `splash_texture` (4032) | Decode `splash-kit.png`, no crop. Missing or broken still means straight to Home. |
| `SPLASH_LETTERS`, `draw_splash_letters` | Delete |
| `draw_splash_hold` (4075) | `draw_splash(p, tex, t, exit)`, a pure function of time, as `scene` is in the generator |
| `draw_splash_release` (4098) | The exit table above |
| `splash_start`, `splash_release` (1058) | Keep. Add `splash_t` and `splash_last` for the clock. |
| `tick` (2065) | Also return true while `splash_t` < 1300, unless motion is reduced. Keep the 1500 ms and release cases. |
| `draw` (4213) | Ends at 460 ms (160 reduced), was 600. Keep `profile::mark("home: splash done")`. |
| `draw_page` (4246) | Add a way to leave out the card's Fire border and ring (4319 to 4345). During the exit call it with `p.rgb(g)` and `draw_bar` true. |

Put the timings in `motion.rs`. `LAUNCH_MS` (360) is already the flight.

### Traps

1. **Key press underflow.** `skip_splash` stores the key's own timestamp, but `draw` compares it with the last tick's. If the key is newer, `now.wrapping_sub(released)` wraps to about 4 billion, and the splash ends with no exit at all. Store `self.now_ms` instead. This looks possible today.
2. **The clock.** `now_ms` is 0 until the first tick, and the first frame is slow because it decodes the kit. Start counting on the second drawn frame, and advance by at most 50 ms a frame. A stall then delays the leap instead of skipping it. Keep the 1500 ms limit on real time.
3. **Fade Home with `Painter::rgb`, not `alpha`.** Home is opaque over black, so `rgb` is an exact fade. `alpha` fades each layer separately and they show through each other. Today's code uses `alpha`.
4. **The top bar.** It is hidden until `splash_done` (`screen.rs:1725`), so today it pops in after Home has faded up. Drawing it inside `draw_page` during the exit fixes that.
5. **`Up` on a remote key** must not release the splash. `screen.rs:1174` already handles this; keep it.

### Tests worth having

The lamp's position at 0, 200, 680 and 1300. The exit at `e` = 0 equal to the plain frame. A key newer than the last tick.

## 6. Cost

Worked out from the geometry, not measured. A screenful is 1920 x 1080 blended pixels.

| | Draw calls | Screenfuls |
|---|---|---|
| First frame, crouch | 9 | 1.8 |
| Leap | 9 | up to 2.3 |
| Valley open, the heaviest | 15 | 3.2 |
| At rest | 0 | 0 |
| Home fading up | Home + 2 | Home (about 2.4) + 0.2 or less |

For comparison, Detail is about 3.1 at rest.

- **Discs.** A disc is all corner to `fs_src.frag`, so it never takes the cheap interior path. The five sky discs are 1.6 screenfuls of the full shader, which is the part most likely to miss 60 fps. If it does, drop ring 4 first, which saves 0.6.
- **Precision.** The shader keeps coordinates in `highp`, so discs over 1000 px stay round.
- **Memory.** 7.5 MB of texture for about two seconds, then freed. Today: 0.6 MB, never freed.
- **CPU.** One PNG decode of 1.87 M pixels, in place of today's 2.07 M. Per frame, only the arithmetic above.
- **Package.** About 103 KB more.
- **Uploads.** `upload_pending` is already limited to two items a frame during the splash. If a backdrop upload (2 MB) causes a hitch, hold backdrops back between 200 and 680 ms.

## 7. Does the handoff match?

The generator builds `splash-v2.png` from the same draws as the app, with the shader's own edge formula and 8-bit rounding after each draw. Its stand-in for the app's first frame equals the PNG in every pixel, and stays equal until 80 ms.

A real GPU may round differently, so expect up to about 2/255 on some edges. webOS may also scale or fade its splash, which only the TV can show.

```
python docs/mockups/make_splash_redesign.py            # all files, built twice and compared, then the checks
python docs/mockups/make_splash_redesign.py preview    # the animation
python docs/mockups/make_splash_redesign.py check      # checks only
```

If the picture changes, copy **both** PNGs to `pkg/`. They must come from the same run.

## 8. Check on the TV

1. The handoff: any jump, flash, shift or brightness change. Capture the first app frame and compare it with `pkg/splash.png`.
2. Frame times from 680 to 1300 ms.
3. Press OK, Back, Up and Right at about 100, 400, 700 and 1200 ms. The lamp must always reach the real focus.
4. Cold launch, warm launch and network off.
5. The dark sky rings on the OLED: visible as clean steps, with no banding or crushing. Also in HDR, if the TV can be in that mode at launch.
6. The o on the first frame, in daylight.
7. Reduced motion on.
8. GPU memory returns to its old level after the splash.

## 9. Open questions

1. **Should a fast launch wait for the landing?** As designed it does not: if Home is ready at 300 ms, the splash leaves at 300 ms and the valley is never seen. I recommend keeping that. To guarantee the landing, make a content-ready release wait until 680 ms, which costs at most 0.7 s. Keys should still leave at once.
2. **Should OK during the splash open a title?** Today the key ends the splash and also acts on Home, so it can open a title nobody has seen yet. Consider letting that first OK only end the splash.
