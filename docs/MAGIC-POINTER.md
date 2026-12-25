# Magic Remote pointer — support plan (December 2026)

Status: planned. The transport layer is already implemented and compiled in `webos-wayland`
(`src/pointer.rs`); nuvio-rs does not consume it yet.

## What exists in `webos-wayland`

- `Connection::has_pointer()` — whether the seat advertised a pointer capability.
- `Connection::take_pointer_events() -> Vec<PointerEvent>` with
  `Enter { surface_x, surface_y }`, `Leave`, `Motion { x, y, time_ms }`,
  `Button { button, state, time_ms }` (`BTN_LEFT = 272`), `Axis { axis, value, time_ms }`, `Frame`.
  Coordinates are surface-local in compositor logical units (surface = 1920×1080 at Dusk).
- Lazily-bound webOS globals (bound on first use; `Error::MissingGlobal` on hosts without them):
  - `wl_webos_input_manager::set_cursor_visibility(bool)`
  - `wl_webos_pointer`: `set_cursor_position(x, y)`, `set_cursor_visibility(bool)`,
    `request_mrcu_standby_timer(ms)`, `take_mrcu_timer_values()`.
- `PointerEvent` units and button/axis enums are already mapped in the crate (see its README).
- Untested on the TV so far: the crate's example `pointer` exercises these; real-TV confirmation
  is pending.

## What is missing in nuvio-rs

1. `app/src/wayland.rs` never drains `take_pointer_events()` and never calls the cursor controls.
2. `nuvio_machine::InputEvent` has keyboard only; there is no pointer input path into the
   Lamplight screens or the playback overlay.
3. No cursor sprite is rendered, and there is no hit-testing against laid-out controls.
4. No idle logic for hiding the cursor / arming the magic-remote standby timer.

## Design

### Two input modes, one pointer state

- Track `PointerState { visible: bool, x: f32, y: f32, last_button_ms, last_motion_ms }` in the
  Wayland loop. Enter/Motion update position and reveal the cursor; Leave hides it.
- **Overlay/normal screens:** the cursor is drawn by the app on the app surface at `(x, y)`
  (a 28 px Lamplight arrow: cream fill, ink outline, accent tip) whenever the pointer is visible
  and the last input was the pointer. Remote D-pad input immediately hides the system cursor and
  leaves it hidden until the next Motion (Magic Remote gyro movement).
- Hide after idle (3 s no motion) via `set_cursor_visibility(false)` and arm
  `request_mrcu_standby_timer(3000)`; any motion calls `set_cursor_visibility(true)` and resets.
  Consult `take_mrcu_timer_values()` only for diagnostics.
- **Cursor rendering cost:** a 28 px sprite is drawn in the same `Painter` frame as the screen
  (no separate surface or blur); for playback it renders through the overlay frame path.

### Hit-testing without rewriting the engine

The Lamplight screens draw with plain `Rect` coordinates; they do not currently publish rects to
the focus engine. Introduce a small `HitMap` (module `app/src/hit.rs`):

- Each `draw_*` function that supports pointer registers hit rects while it draws
  (`hit.push(HitId, Rect)` in the same order as its controls). The app keeps the map from the last
  frame per page.
- On `PointerButton { button: 272, Pressed }`, the loop resolves the top-most rect under the
  cursor and maps `HitId` to the same action the D-pad `Ok` would run:
  - Home: poster cards, Play/Details, sidebar/top-bar rows.
  - Movies/Series grid: poster cards (opens Detail; pointer focus ring follows hover).
  - Search: query field (focus field / show OSK), result card, keyboard keys on the simulator.
  - Detail: Play, source rows, episode cards, Back, top bar.
  - Settings/Library/TorBox: action rows and `Connect TorBox`.
- Hover: on Motion over a hit rect, move the app's focused index to that control and invalidate
  (repaint). Focus ring = accent, as today. This keeps one focus model: pointer moves the same
  `FocusKey` the D-pad uses; there is no second highlight.
- Wheel (`Axis`): on catalog grids, scroll rows; in Detail sources, move selected source (visual
  only, no activation).

### Playback overlay

- Overlay controls (`−10s`, `Play/Pause`, `+30s`) register hit rects in the overlay frame. Pointer
  movement reveals the overlay and cursor, hit-tests on click, and reuses the same
  `request_pause/play/seek` calls as remote keys (`PLAYBACK-CONTROLS.md`).
- Pointer motion resets the overlay idle timer. Clicking the scrim outside the bar hides it.

### Integration points

- `Connection` already dispatches pointer events only when the seat has a pointer; keep all
  pointer code behind a runtime `has_pointer()` check so TVs with an ordinary remote (no pointer)
  behave exactly as today.
- `app/src/wayland.rs`: drain pointer events next to `take_key_events`, maintain `PointerState`,
  hide cursor on key events (`set_cursor_visibility(false)`), show on motion.
- `nuvio_machine` needs no new event type for v1: pointer resolves to the same key press actions
  at the app layer (the screens stay driven by existing `Key` actions and `focus()` moves).
- `app/src/screen.rs`: inject a `PointerOverlay` snapshot into the draw pass; draw cursor last
  (over everything, including the playback overlay); during playback route `HitId` to control
  calls.

## Milestones

- **M-P0** — verify on the TV that `webos-wayland`'s existing pointer example receives Motion /
  Button / Enter on the real Magic Remote and that `set_cursor_visibility(false)` hides the system
  cursor; record button codes and motion cadence in `docs/`.
- **M-P1** — Wayland loop plumbing: drain pointer events, `PointerState`, cursor show/hide on
  motion vs key, draw the cursor sprite on normal screens.
- **M-P2** — `HitMap` + hover focus + click activation on Home, top bar, Movies/Series, Search,
  Detail, Settings, Library, TorBox.
- **M-P3** — playback overlay pointer support + overlay auto-show/hide.
- **M-P4** — wheel scrolling on catalogs/sources, edge autoscroll, pointer in the Search OSK
  (tap keys on TV keyboard? the webOS OSK is compositor-drawn and already pointer-capable).

## Risks / open questions

- Surface-local coordinates can exceed 1920×1080 if compositorGeometry changes; clamp/scale by the
  drawable size. Confirm on the 9.2.4 TV (`wl_output` currently 1080p).
- `wl_webos_pointer` is LG-proprietary; if `MissingGlobal` is returned, pointer still works via
  `wl_pointer` for motion/click — only the custom cursor hiding/standby needs the LG globals.
- Focus-pointer reconciliation: hovering must not fight D-pad focus during key repeat; define
  "pointer owns hover until the next key press", matching M-P1's cursor rule.
