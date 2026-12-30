# Motion & physics proposal (v2, post-Opus review)

Status: **M0–M3 implemented in the tree, 30 December 2026** (TV verification pending):
- M0: frame clock clamp/refresh, shared page-transition gate, wrapping-millisecond glides,
  `nuvio_ui::Spring` tokens/specs, `MotionMode` preference plus Settings row, upload budgeting
  while animating.
- M1: Home resting-strip spring (`STRIP`, ±252 px clamped, clipped right of the open card),
  static top bar through page entrances (chrome drawn outside the animated painter), depth-aware
  entrance (deeper = 200 ms fade+11 px rise; Back = 140 ms opacity only; Reduced = 80 ms fade),
  Detail entrance restarts when title data arrives.
- M2: playback smoke controls fade 120 ms in / 160 ms out as one group, reversed from the current
  opacity mid-fade; hiding remembers the visual mode until the fade completes; loading/seek/notes
  stay immediate; reduced motion caps fades at 100 ms; overlay ticks sleep 4 ms while fading.
- M3: Detail source list 120 ms fade + 12 px upward glide entrance (instant close; final hit
  rectangles kept), bookmark icon save pop (≤4%), button press feedback (0.97 inset release).
Tests green on host and wayland clippy; benchmark re-run vs `docs/profile-baseline.txt`.
Earlier status: proposal revised after an Opus 5.6 review of v1 and the code; app-wide
quality/complexity guardrails landed (section 7.2). This document replaces v1.

Goal: one coherent, cheap, interruptible motion system across Nuvio, tuned for a 10-foot TV remote
and Magic Remote, OLED, and the Mali-G57 GPU.

---

## 1. What the app does today (audited)

| Where | Today | Implication |
|---|---|---|
| `app/src/motion.rs` | Fixed tokens: `LEAVE_MS 90`, `STEP_MS 160`, `PAGE_MS 200`, `FLIGHT_MS 240`, `DEVELOP_MS 300`, `DIM_MS 170`, `LAUNCH_MS 360`, `RISE 28`; `out_cubic`, `in_out_cubic`, `ease` | Fixed-duration only; many tokens unwired |
| Page change (`screen.rs`) | Whole content alpha `0.12→1` + 11 px rise over 200 ms; top bar included in the animated painter | Same for every direction; chrome moves with content |
| Home (`lamplight.rs`) | Focused card + Fire ring are a **fixed slot** on the left; resting posters redraw at new positions instantly on each move. Backdrop waits 300 ms rest, then 200 ms fade out / 300 ms fade in. `focus_changed_ms` only gates the sky. | There is no card lift to animate — the strip is what moves |
| Splash | Fixed 600 ms script, lamp flight 360 ms, hold ≤1500 ms | Choreographed; not cancel-aware enough |
| Detail v2 | Everything appears instantly; source panel pops; bookmark swaps instantly; no press state | Snappy but flat |
| Playback controls | Smoke UI appears/disappears at full opacity; dots step every 300 ms; stats/pickers pop | Missing V4's 120/160 ms fades |
| Pointer | Cursor teleports; no click cue | PC-like, not lamp-like |
| `paint_frame` | Every presented frame clears and redraws the **whole page** | "Clipped redraw of affected content" was wrong in v1; motion costs full-page draws |
| Frame clock (`screen.rs::frame_tick`) | `dt_us` is an unclamped `u32`; `wayland.rs` does not refresh `last_ms` during playback | Returning from a >~71 min playback overflows it; must fix before springs |
| Redraw gates | Non-Home pages only tick for 240 ms after a page change; Home (`step_lamplight`) handles ticks separately and ignores page transitions | Returning to Home could sit at 12% opacity until another redraw; verify/fix |
| `s2.rs` | Sleeps 10 ms after each swap, leaving ~6.7 ms of a 60 fps frame | Too tight once playback UI fades |
| Allocations | `draw_page` copies row items / re-wraps text; `draw_detail` clones rows, seasons, saved ids every frame | Full-frame CPU cost is real; motion must not add to it |

---

## 2. Research notes (30 December 2026)

### 2.1 Material 3 Expressive physics

- Springs replace duration+cubic for interaction motion; defined by stiffness, damping and initial
  velocity. Two schemes: standard (utilitarian, minimal bounce) and expressive (bouncy, hero
  moments). Two position types: **spatial** (movement, may overshoot) and **effects** (colour,
  opacity — never overshoot, ζ = 1).
- Springs are target-seeking and retargetable: new input changes the target, motion continues from
  current position/velocity.
- Published composite curves resolve roughly fast 350 ms, default 500 ms, slow 650 ms for spatial;
  effects 150 / 200 / 300 ms. Product motion should mostly use one scheme; reduced motion drops
  spatial movement and bounce.

Sources: <https://m3.material.io/styles/motion/overview/how-it-works>,
<https://m3.material.io/styles/motion/overview/specs>,
<https://m3.material.io/styles/motion/easing-and-duration/applying-easing-duration>

### 2.2 Apple HIG + tvOS focus

- Motion is purposeful, optional, cancellable; never block input waiting for animation. Avoid
  animating high-frequency interactions unless subtle. Feedback should match expectation; state
  must never rely on motion alone.
- tvOS focus: focusing animations are **faster and more prominent**, unfocusing is **slower and
  subtler**; timing adapts to focus **velocity** (fast traversal → faster animations); off-screen
  arrivals wait; coordinated focus updates share timing.

Sources: <https://developer.apple.com/design/human-interface-guidelines/motion>,
<https://developer.apple.com/design/human-interface-guidelines/focus-and-selection>,
<https://developer.apple.com/documentation/uikit/uifocusanimationcoordinator>,
<https://nonstrict.eu/wwdcindex/wwdc2017/224>

### 2.3 Fluid interfaces, durations, accessibility

- WWDC 2018: respond in the same frame, expect ~100 ms perception threshold; allow constant
  redirection; retarget from current velocity; carry gesture velocity into the settle; predict
  endpoints from release velocity.
- Fluent 2 / IBM Carbon / NN/g: most UI motion 100–500 ms; micro feedback ~100 ms; accelerate out,
  decelerate in; exits shorter than entrances; bigger elements slower; too long is more common than
  too short. WCAG 2.3.3: interaction-triggered motion must be disableable unless essential
  (vestibular safety: parallax, large slides, zoom are typical triggers).
- TV focus conventions (Android TV): scale, border, glow, colour cues; focus scale defaults
  1.025× / 1.05× / 1.1×; 10-foot readability first.

Sources: <https://developer.apple.com/videos/play/wwdc2018/803/>,
<https://fluent2.microsoft.design/motion>,
<https://github.com/carbon-design-system/carbon/blob/main/packages/motion/README.md>,
<https://www.nngroup.com/articles/animation-duration>,
<https://www.w3.org/WAI/WCAG22/Understanding/animation-from-interactions.html>,
<https://developer.android.com/design/ui/tv/guides/styles/focus-system>

### 2.4 Borrowed from `ipod-os`

`../freemyclassic/ipod-os/docs/ui-physics.md`: deterministic **Glides** (pure function of elapsed
time, a dropped frame never bends the path, testable at any timestamp) for fixed one-shots, plus
`physics.rs` bodies for retargetable springs. Their fixed 8 ms steps were a fixed-point ARM9
requirement; on webOS we use the existing closed-form f32 spring instead (section 4).

### 2.5 React Bits and similar libraries

React Bits (`DavidHDev/react-bits`) is a 240+ component catalogue built on GSAP/CSS/Motion; most
effects are web-first. Adopted/rejected ideas:

| Idea | Source | Decision |
|---|---|---|
| Animated List: gliding selection with arrow keys | React Bits | **Deferred (M4)** as shared pill for tabs/lists only if TV timings allow; in-page focus stays instant in v1 |
| Animated Content / Split Text / Blur Text | React Bits | **Cut**: blur is expensive; per-glyph/Latin entrance hurts couch reading; page entrance handles new content |
| Shared layout `layoutId` morphs | Motion for React | **Cut for v1**: source-list morph re-truncates text; not worth the moving text/rect cost |
| Bookmark/press "pop" micro spring | React Spring / Motion | **Keep** (≤5% overshoot, safe Rust values) |
| Count Up | React Bits | **Cut** for v1 (playback time must be truthful; stats can wait) |
| Click Spark | React Bits | **Deferred**: optional single SDF click ring later, no particles |
| Tilted Card / Spotlight / Border Glow | React Bits | **Cut**: pointer-only, conflicts with 10-foot focus and low-GPU rule |
| Trailing cursor | general | **Reject**: clicks use the true pointer position; a trailed drawn cursor would be in the wrong place |
| Looping marquees / mesh gradients / bounce cards | React Bits | **Reject** on OLED/Mali-G57 (idle burn + distraction) |
| Target-seeking springs, retarget with velocity | React Spring | **Keep** as model; implemented on existing `nuvio_ui::Spring` |

Sources: <https://github.com/DavidHDev/react-bits>, <https://reactbits.dev/>,
<https://motion.dev/docs/react-layout-animations>,
<https://www.react-spring.dev/docs/advanced/config>,
<https://www.figma.com/blog/how-we-built-spring-animations>

---

## 3. Principles (revised)

1. **State on the key press; motion is only visual.** Focus rings, labels, icons, and selection are
   correct in the same frame (key-down). Springs animate secondary cues only. Nothing waits for an
   animation.
2. **One accent object.** The Fire focus ring/pill is the single moving indicator; it never changes
   hue. In-page indicator changes stay **instant** in v1 (BRAND §5 rule preserved); gliding pills
   are an optional later amendment, not a silent override.
3. **Springs for retargetable movement; Glides/Ramps for fixed one-shots.** Effects (opacity,
   colour) use ζ = 1 or short tweens; never overshoot. Spatial overshoot only on micro buttons/icons
   (≤5%).
4. **Interrupt, never queue.** New input retargets from current value/velocity. Repeated/held input
   never trails: at 90 ms repeat the strip trail is about 0.6 poster, acceptable; otherwise snap
   intermediate moves.
5. **Respect existing specs unless amended explicitly.**
   - `BRAND-TRANSITIONS.md`: outgoing page is **cut** (no crossfade), in-page focus is instant,
     no poster scale on focus, logo stays inside the opening rule, lamp flight between pages stays
     **deferred** (not silently dropped).
   - `PLAYBACK-CONTROLS-V4.md`: smoke UI fades **120 ms in / 160 ms out, fade only, no rise or
     stagger**; skip chip appears at once; dots keep the 300 ms step; played bar is truthful and
     never eased. This supersedes BRAND §6.4's 20 px controls rise.
6. **10-foot legibility first.** No blur, DOF, 3D, tilt, or tiny wiggles. Motion is felt at 3 m.
7. **Optional and cancellable.** One `MotionMode { Full, Reduced }` setting from M0; every
   animation is interruptible and never blocks Back/OK.
8. **Budgeted.** Idle = zero draws/ticks; only animation tick sources request frames; final frame
   always painted; no new shaders/textures/dependencies.

---

## 4. Technical design (corrected)

### 4.1 Reuse the engine — do not write a new integrator

The repo already has:

- `nuvio_ui::Spring` (`crates/ui/src/lib.rs`): `step(target,k,dt)`, `step_zeta(target,k,zeta,dt)`,
  `land_if_still(target,dt)`, `jump`; `nuvio_gfx::gfx::spring` / `spring_zeta` are exact
  closed-form solutions.
- `nuvio_machine::motion`: `FRAME_DT_CLAMP = 0.05`, `moving(pos,target,vel,dt)` rest test,
  `spring`, `spring_zeta`, `Ramp`.

`app/src/motion.rs` becomes **tokens, curves and tiny helpers only** (glide wrappers, token specs,
Reduced mapping). No second spring implementation; `xtask`/clippy guard against a parallel type.
Use existing `land_if_still` / `nuvio_machine::motion::moving`; do not invent `|x-target| < 0.01`
or `|v| < 0.01` thresholds — animate 0..1 progress or pixel distances where 1e-3 is meaningful,
and snap via `jump`.

### 4.2 Clock and redraw prerequisites (M0)

- Fix `frame_tick`: compute `dt_us` with saturating subtraction and clamp to
  `FRAME_DT_CLAMP` (50 ms). Refresh `last_ms` during playback so returning from a long session
  never overflows or jumps.
- Add **one** shared `is_animating(now)` check covering page transitions, splash, controls and
  per-page springs; use it in both Home (`step_lamplight`) and non-Home (`step`) tick handlers.
  Today non-Home only redraws for 240 ms after page change and Home ignores page transitions —
  reproduce and fix the Home-return opacity bug in the simulator first.
- Start page-transition clocks on the first **drawn** frame and restart when Detail data arrives
  so entrances do not play behind "Loading title".
- Limit `upload_pending` uploads per frame while animating (avoid one frame uploading many
  plates/skies/stills).
- `s2.rs`: reduce the 10 ms sleep while playback UI is fading; never delay the 600 ms Back guard.

### 4.3 Tokens (corrected math)

Closed-form helpers use `k = stiffness`, `ζ = damping ratio` (mass = 1). Critical damping to
within 1% settles in roughly `6.64 / sqrt(k)` seconds: `k ≈ 1360` for ~180 ms, `k ≈ 650` for
~260 ms. Use existing `Spring`/`moving`; numbers below are starting points to verify on the
simulator/TV.

| Token | Type | Initial values | Notes |
|---|---|---|---|
| `STRIP` | spatial spring | `k ≈ 1100`, ζ 0.92 | Home resting-poster strip offset: ±252 px → 0, clamped to one poster; ~200 ms |
| `PAGE_RISE` | Glide/Ramp | 140–200 ms, ≤12 px rise, out-cubic; exit: cut | Deeper navigation only; Back = fade only |
| `PRESS` | spatial spring | scale 1.0→0.97 on down, release via `step_zeta` ζ 0.72, `k ≈ 600` | Micro button/key feedback; overshoot ≤4% |
| `POP` | spatial spring | scale 1.0→1.04, ζ 0.72; return from velocity; or 2-phase scale with ≤5% | Bookmark save only; removed on reduce/unsave |
| `EFFECT_IN` / `EFFECT_OUT` | tween/ζ=1 | controls/smoke 120 ms in, 160 ms out; source panel 120 ms in; details as section 5 | Opacity only; never overshoot |
| `SOURCE_RISE` | Glide | 120 ms, 12 px upward entrance only; close instantly | Detail source list; no scale/morph |
| `FOCUS_RING` | instant | 0 ms | State on key-down; no ring travel |
| `CURSOR_PULSE` | optional M4 | 120 ms ring pulse | No cursor trail |
| `SKY` | existing | 300 ms rest → 200 ms out → 300 ms in | Keep unchanged (EFFECT curves) |
| `LOADING_DOTS` | existing | one step per 300 ms | V4 rule; do not smooth to sine |

Reduced mode (`MotionMode::Reduced`): all spatial springs become immediate (`jump`), POP/PRESS
disabled, strip offset snaps, source list appears without rise, page entrance = 80 ms opacity fade
(or instant with fade only where needed), controls fades capped at 100 ms; focus/ticks unchanged.
Built into helpers in M0, with the Settings row shipped at the same time.

### 4.4 API shape

```rust
// app/src/motion.rs — tokens + small helpers over existing engine types.
pub const STRIP_K: f32 = 1100.0;
pub const STRIP_ZETA: f32 = 0.92;
pub const PRESS_ZETA: f32 = 0.72;
pub const PAGE_RISE_MS: u32 = 180;
// Reduced mode checks live here once, not at each call site.
pub fn spatial(k: f32, zeta: f32, reduced: MotionMode) -> Option<(f32, f32)>;
pub fn glide(now: u32, start: u32, ms: u32) -> f32; // pure wrapping-millisecond ramp
```

State stores `nuvio_ui::Spring` values beside the state they drive; no registry, no heap.

---

## 5. Screen-by-screen (v2)

### Home
- Focused card/poster stay in the fixed left slot; **no lift/scale on Home** (there is nothing to
  lift; the open card is already the focus frame).
- Animate the **resting strip** only: draw final resting positions offset by `strip_offset`, add
  `±252` on Left/Right, spring offset to zero via `STRIP`; clamp overshoot to one poster
  width so no poster from two cells away crosses under the glass card (BRAND §6.3). Ring/caption
  switch instantly.
- Row Up/Down: switch rows immediately (ring/caption instant); allow only existing sky rest
  crossfade. No row slide in v1.
- Hovering a resting poster currently selects it and shifts the strip under the pointer; document
  and test on simulator. Consider click-only selection there if it causes pointer churn.
- First load / refresh: no stagger in v1 (cut). Loading errors remain static text.
- Sky unchanged; upload limiting (4.2) applies.

### Movies / Series / Library grids
- Focus ring instant; no scale (BRAND). Grid window jump stays instant in v1.
- Optional M4: spring row scroll (394 px) only if TV frame times allow; requires drawing a third
  row and clipping under top bar. Not in v1.
- Empty Library, Settings, TorBox rows: instant focus fills as today; no lift.

### Page transitions
- One entrance: going **deeper** (sections → Detail, Movies/Series/Search → Detail) fades content
  in over 180–200 ms with a small rise (≤12 px, glide). Going **back** fades only (~140 ms).
  No directional slide variants, no outgoing crossfade (BRAND cut).
- Top bar must remain completely still: requires two painters (chrome static; content animated)
  because Home/Detail currently draw the bar inside the animated page. Plan this refactor in M1.
- Page clocks start on first drawn frame/data arrival (4.2). Reduced motion: 80 ms fade only.

### Detail v2
- **Source list**: open with 120 ms opacity fade + 12 px upward glide; close instantly. No
  button-to-panel morph, no per-line stagger, no rail nudge, no loading pulse, no episode-text
  crossfade. Keep the pointer hit geometry tied to final rectangles, never animated positions.
- **Bookmark**: keep a small POP (≤4–5% scale) on save, simple fade/instant on remove; failure
  state stays static alert text. Keep actions on key-down.
- **Buttons/segments**: press scale 0.97 via `PRESS` (release spring) is allowed; Focus fill stays
  instant. No sliding highlight between differently sized buttons in v1.
- **Detail enter**: covered by page entrance; wait for fatal data before starting (4.2); hero and
  words fade with content. No stagger.
- Pointer detail hover/click keeps existing behaviour, using final rects.

### Search
- Only the shared page entrance
  (keyboard and results together). No per-key result animations, no stagger, no typing caret
  loop beyond existing static rendering.

### Playback controls (V4 wins)
- Smoke UI: show fade **120 ms**, hide fade **160 ms**, **no rise, no stagger** (supersedes
  BRAND §6.4's 20 px rise). If hidden mid-fade, new input reverses from current alpha; hiding must
  remember the previous mode and must not delay the 600 ms Back guard or the stop arm.
- Skip chip: appears at once; no fade-in (V4). May fade out when cleared if V4/TV check allows;
  keep existing timers.
- Loading dots: keep 300 ms stepping (V4), no sine loop (fewer redraws while stream struggles).
- Progress/seek: played bar is truthful (no easing); target handle already communicates the jump.
  No smoothing of the actual bar.
- Stats card and Audio/Subtitle pickers: opacity fade 140 ms in / 120 ms out (no slide/scale) or
  instant if V4 spec says so; keep existing auto-hide timers. Read V4 §9 wording during M2 and
  follow it exactly.
- `s2.rs` swap sleep reduced only during fades; one transparent frame on hide still guaranteed.

### Pointer
- Draw cursor at true pointer position (no trail). Optional single click ring (SDF circle, 120 ms)
  deferred to M4. No tilt/spotlight/parallax in v1.
- D-pad press hides pointer instantly as today.

### Splash
- Leave the splash alone in v1 (no spring rewrite). Note as deferred: lamp flight between pages
  from BRAND remains unimplemented and is not part of this proposal.

---

## 6. Reduced motion

- `Settings → Motion: Full / Reduced`, persisted; default Full. Reduced is built into helper
  functions in M0 and shipped with the Settings row, not deferred to M5.
- Reduced matrix: no spatial translation/scale/bounce/stagger/parallax; strip offset = 0; page
  entrance = 80 ms opacity fade; source list/controls fades capped at 100 ms; focus/ticks unchanged.
- State never depends on motion: ring/fill/icons/checkmarks/labels already carry focus.

---

## 7. Cost and quality guardrails (app-wide)

### 7.1 Runtime cost model (honest)

- Every presented frame clears and redraws the **whole page** via `paint_frame`. The cost of motion
  is therefore the full page draw at 60 fps — not a clipped sub-rect. Measure that first on the
  TV using `NUVIO_PROFILE`/`gpu_timer` for Home, Detail, Search, playback overlay, before adding
  motion; record baseline frame ms in the quality ledger.
- Motion adds no shader, no blur, no texture, no extra pass. Watch full-screen uploads
  (`upload_pending`) and per-frame clones/wraps in `draw_page`/`draw_detail`; limit uploads while
  animating and consider caching layout only if measurements demand it (separate task).
- Motion helpers allocate nothing; state is plain `Spring`/`u32` fields. Tests must prove a
  settled screen requests **no redraws** (shared animating gate) and idle ticks stop.
- If measured TV frame time on a screen is already near 16.6 ms, do not add motion to that screen;
  fix the draw cost first.
- Startup/memory limits from v1 remain **record-only** until variation is known; not hard CI gates.

### 7.2 Landed app-wide quality gates (from ipod-os, adapted)

Already implemented in this tree (see `docs/QUALITY-BASELINE.md`):

- Workspace clippy lints: `too_many_lines`, `too_many_arguments`, `cognitive_complexity`,
  `type_complexity` = deny (defaults: 100 lines, 7 args, cognitive 25). Vendored crates keep their
  exemptions; os build script/storage vendored modules explicitly exempt.
- 23 legacy Nuvio-owned functions over limits (17 default + 6 Wayland-only) carry **`#[expect(clippy::<lint>, reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md")]`** (31 total complexity allowances including 8 existing `too_many_arguments` allows) so fixing a function fails the build until the expectation is
  removed. New code must not add allows; `draw_detail` (787 lines) is not refactored as part of
  motion work.
- `cargo xtask quality [--check | --update-baseline]`: pure-Rust source/artifact report and
  ratchets over `docs/quality-baseline.txt`: owned `unsafe` tokens, legacy complexity allowances,
  Cargo.lock package count, IPK size budget (+64 KiB over baseline when present). Reports owned
  code lines/tests/unwrap counts and host binaries without gating them.
- CI host job runs `cargo xtask quality --check` + `cargo xtask check`; TV job runs
  `quality --check` after IPK build (IPK size gate).
- Baseline measured 30 Dec 2026: owned files 32, owned code lines 17,568, 76 owned tests,
  owned unsafe 23, owned unwrap 58, legacy complexity attrs 31, lock packages 198, host simulator
  debug 133,297,000 B, release 2,967,264 B, IPK 12,653,056 B.
- Heavy tools stay local/periodic (see `docs/QUALITY-BASELINE.md`): `rust-code-analysis-cli`
  (baseline: `draw_detail` cog 313/cyc 153/826 SLOC; `screen::step` 143/111/358; totals app cog
  3096, cyc 3836, SLOC 14,454 over 944 functions), `cargo-geiger`, `cargo machete`, `cargo deny`,
  `cargo audit`, `cargo hack`, `cargo nextest`, `cargo llvm-cov`, `cargo mutants`,
  `cargo bloat`, `cargo llvm-lines`.
- **Not required gates for motion**: mutants, Miri, geiger, feature-hack, llvm-lines, 95% coverage
  or a general coverage gate. Do keep motion helpers unit-tested (see below) and optionally run
  local tools per milestone.
- Motion review budget: helper functions cognitive ≤15 / cyclomatic ≤15 / ≤60 logical lines
  (stricter than the 100/25 clippy gate); no new dependencies (lock ratchet); no new unsafe;
  no new shader/texture. Every milestone records binary/IPK size, startup and TV frame notes in
  the ledger.
- Tests for M0: spring/glide math sanity through the existing engine, retarget continuity, clock
  clamp on 50 ms+ stalls, Reduced mapping, and a test that a settled screen requests no redraws.
- Note CI runs on `pull_request` + `workflow_dispatch` only; direct pushes rely on manual
  dispatch or a PR.

---

## 8. Milestones (tightened per review)

1. **M0 · Foundations (no visible redesign):** fix frame clock clamp/playback refresh; shared
   animating/redraw gate + Home-return bug reproduction/fix; tokens/helpers on existing
   `nuvio_ui::Spring`; `MotionMode` setting and reduced paths; upload limiting during motion;
   TV/simulator baseline frame measurements recorded. Quality baseline/lints already landed.
2. **M1 · Home strip + page entrance:** resting-strip spring, page entrance with static top bar
   (two painters), clock start rules. **Stop here for a TV check** (frame time, feel, reduced).
3. **M2 · Playback fades:** V4 120/160 ms fade only, reversal/hide semantics, skip-chip/dots
   unchanged per V4; shorten swap sleep while fading.
4. **M3 · Detail touches:** source-list 120 ms fade/12 px rise entrance with instant close,
   bookmark POP, button press feedback. Verify pointer final rects.
5. **M4 · Optional, only if TV frame times allow:** grid scroll sliding, gliding top-bar/season
   pills (requires explicit BRAND amendment), click ring. Tilt/spotlight/shared morphs/count-up/
   cursor trail/splash changes are cut from v1.

Each milestone: `cargo xtask check`, `cargo xtask quality --check`, simulator capture, Opus live
user-test for UI changes, and TV verification when the device is available.

---

## 9. Decisions proposed / open questions

- **Scheme:** standard/restrained (M3 standard-like), with small bounce only on bookmark POP and
  button press (`PRESS` ζ 0.72). Confirmed by Opus recommendation; flag if expressive is wanted.
- **Keep in-page focus instant in v1** (BRAND §5). Voting for gliding pills later requires amending
  BRAND; deferred M4.
- **Lamp flight between pages** from BRAND stays explicitly deferred; not implemented here.
- **Splash unchanged** in v1 (deferred spring rewrite).
- **Click ring** deferred M4; tilt/spotlight/cursor trail rejected.
- **Reduced motion setting** under Settings (plain action row or small submenu — implement as row
  `Motion: Full/Reduced` toggled by OK, matching existing rows).

---

## Sources

- Material 3: <https://m3.material.io/styles/motion/overview/how-it-works>,
  <https://m3.material.io/styles/motion/overview/specs>,
  <https://m3.material.io/styles/motion/easing-and-duration/applying-easing-duration>
- Apple: <https://developer.apple.com/design/human-interface-guidelines/motion>,
  <https://developer.apple.com/design/human-interface-guidelines/focus-and-selection>,
  <https://developer.apple.com/documentation/uikit/uifocusanimationcoordinator>,
  <https://nonstrict.eu/wwdcindex/wwdc2017/224>,
  <https://developer.apple.com/videos/play/wwdc2018/803/>
- Fluent 2: <https://fluent2.microsoft.design/motion>
- Carbon: <https://github.com/carbon-design-system/carbon/blob/main/packages/motion/README.md>
- NN/g: <https://www.nngroup.com/articles/animation-duration>
- WCAG 2.3.3: <https://www.w3.org/WAI/WCAG22/Understanding/animation-from-interactions.html>
- Android TV focus: <https://developer.android.com/design/ui/tv/guides/styles/focus-system>
- React Bits: <https://github.com/DavidHDev/react-bits>, <https://reactbits.dev/>
- Motion layout: <https://motion.dev/docs/react-layout-animations>
- React Spring: <https://www.react-spring.dev/docs/advanced/config>
- Figma springs: <https://www.figma.com/blog/how-we-built-spring-animations>
- Local: `../freemyclassic/ipod-os/docs/ui-physics.md`, `tooling.md`, `quality-baseline.md`;
  `docs/QUALITY-BASELINE.md`, `docs/quality-baseline.txt`; `docs/BRAND-TRANSITIONS.md`,
  `docs/PLAYBACK-CONTROLS-V4.md`.
