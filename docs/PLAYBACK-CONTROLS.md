# Playback controls — plan (December 2026)

Status: P1 implemented (`UriSession` control API, below); overlay UI is next.

## Progress

- **P0 (done)** — discovery of `UriSession` / `UriProbe` / `UriMedia` surfaces and the compositing
  rule (app surface above plane, transparent buffer).
- **P1 (done)** — `UriProbe::media_id()` / `position_ms()`, `UriSession::control_state()`,
  `request_pause()`, `request_play()`, `toggle_pause()`, `request_seek()` / `request_seek_by()`
  (single-flight seek: a newer target waits for the current seek's reply, then is sent),
  `ControlState`; control replies use request ids above `CONTROL_REQUEST_BASE` and are consumed
  before the lifecycle/probe see them. `cargo test -p nuvio_play_uri --features devtriggers`
  262 passed. Not yet called from `app/src/s2.rs` and untested on the TV.
- **P2 (implemented, host-compiled; TV unverified)** — `app/src/controls.rs` overlay state
  machine + `lamplight::draw_controls` (glass bottom bar: elapsed clock, −10s / Pause|Play /
  +30s, dynamic accent focus, notes); `s2::play_session` routes remote keys through the overlay
  (OK shows/activates, Back hides then stops, Left/Right seek when hidden or move focus when
  visible, PlayPause/Rewind/FastForward/Stop), paints only while visible and commits one
  transparent frame when hiding. No total duration yet (protocol does not parse it).

## What exists today

- `app/src/s2.rs::play_session` runs one `UriSession` from `crates/play-uri`
  (`uriprobe_drive.rs`) over the exported-window hardware plane. It owns a loop that only polls
  `WindowEvent` / `RemoteKey` (Back stops), advances the probe, and sleeps 16 ms. The app window's
  buffer is committed **once**: one transparent frame (`glClearColor(0,0,0,0)`) so the Starfish
  video plane below the app surface shows through. No other frames are drawn during playback.
- Input while playing comes from `connection.take_key_events()` (webOS `wcode` already mapped by
  `webos_wayland::RemoteKey`). Only `Back` is read.
- `crates/play-uri/src/uriprobe.rs` is a **probe** state machine, not a player controller. It can
  issue `UriCall::Play/Pause/Seek` only from scripted drive variants (`Variant::Drive`, `AtLoad`)
  for the S2 gate. It records `last_time` (`currentTime`) and `media_id` privately; there is no
  public control API.
- `crates/play-uri/src/backend.rs` and `uri_lifecycle.rs` already model Pause/Resume/Seek
  operations and their service replies for the engine route, but the app uses the probe route.
- The app surface is composited **above** the hardware video plane: anything we draw with alpha > 0
  is visible over video; alpha 0 leaves the plane visible. `nuvio_ui::Painter` is available through
  the same GLES2 context and `init_renderer()` has already run.
- `webos_wayland` exposes Magic Remote pointer events (`take_pointer_events`) and cursor controls
  (`has_pointer`, `set_cursor_visibility`, `set_cursor_position`, standby timer).

## Design principles

1. **The plane is the picture.** Controls are a transient overlay drawn on the app surface with a
   transparent background (clear alpha 0, draw only where the overlay has pixels). When the
   overlay hides, commit a transparent frame once and stop drawing — zero cost while watching.
2. **One controller, one state.** The overlay renders a `PlaybackState` snapshot:
   `{ position_ms, duration_ms, paused, buffering, volume? }` and a `OverlayVisibility` state.
   Position/duration come from `currentTime`/`duration` service events, never from a local clock
   extrapolation (the service is the source of truth; local ticking only smooths the progress bar
   between events).
3. **Controls are explicit arguments, not Back.** Back hides the overlay if shown; Back when
   hidden keeps today's meaning (stop playback). OK toggles the overlay. Left/Right seek −10 s /
   +30 s (with a scrub hint), Play/Pause toggles pause. Up/Down only move the overlay's internal
   focus once shown.
4. **The plane pacing is untouched.** Overlay frames are drawn only when visible or animating
   (fade in/out, scrub hint); while hidden the loop returns to the existing 16 ms poll.

## Playback control API in `play-uri` (first implementation slice)

Add a small, public controller on `UriSession` rather than teaching the probe new variants:

- `Probe` gets `pub fn media_id(&self) -> Option<&str>` and `pub fn position_ms(&self) -> Option<i64>`
  plus `pub fn duration_ms(&self) -> Option<i64>` (captured from `currentTime`/`duration` events).
- `UriSession` gets:
  - `pub fn control_state(&self) -> ControlSnapshot` — media id presence, position, duration.
  - `pub fn request_pause(&mut self)`, `request_play(&mut self)`, `request_seek(&mut self, ms: i64)`.
  - Each request builds an existing `UriCall` (`Pause { media_id }`, `Play { media_id }`,
    `Seek { media_id, position }`) and sends it through the existing `UriMedia::call` transport
    with a dedicated request id range and the same reply-queue discipline the lifecycle uses.
- **Replies must not corrupt the probe.** Control replies are filtered out before reaching
  `UriProbe::step` (tag/request-id owned by the control path); they update only the controller
  snapshot: pause ack → `paused = true` optimistic at request time and reconciled on `paused`
  event/ack; seek → show target while pending, clear on `seekDone` or timeout.
- Request coalescing: one pending seek at a time, superseded seeks replace the target so fast
  Left/Right presses never queue more than one call (the service answers one `seekDone` per
  call). Seek is only sent once the session reports a media id and `duration_ms`.
- Tests: reuse the fake `UriMedia` from `backend.rs` tests — pause/play/seek payload shapes,
  coalescing, stale reply after stop, and that probe gating still passes unchanged.

## Overlay UI (`app/src/controls.rs`)

Lamplight-styled, drawn on the app surface over video:

- **Bottom bar** (auto-hides): glass stripe full width at y ~880..1040 with a 10 px progress track
  (cream track, dynamic accent fill from the selected title, buffered band optional), elapsed and
  remaining time labels in National Park tabs (tabular digits), and three large circular controls:
  `−10s`, `Play/Pause`, `+30s` (focus ring = dynamic accent; focused control filled accent + INK
  glyph).
- **Top strip** while overlay is visible: title name (and `S1 E4 · Episode` when series), source
  summary (`4K · Dolby Vision · Atmos`), and a pause badge when paused.
- Overlay state machine: `hidden → visible (user show) → idle 4 s → hidden`; any remote key
  resets the idle timer. `paused` holds the overlay visible. Fade is a 120 ms alpha ramp done
  only while animating.
- Rendering path: reuse `nuvio_ui::Painter` with the existing `init_renderer` fonts; draw into the
  window's EGL surface (`glViewport` = drawable), clear alpha 0, paint only overlay pixels, then
  `gl.swap_buffers()`. When hiding, clear alpha 0 and swap once, then stop swapping.
  Verify colors: `Painter` text glyphs write premultiplied alpha? Check `gfx` shader blend funcs
  and add a pre-multiplied variant only if the overlay fringe is dark on the plane.

## Remote mapping while playing

| Key | Hidden overlay | Overlay visible |
| --- | --- | --- |
| OK | show overlay | activate focused control (play/pause if none focused) |
| Left / Right | seek −10 s / +30 s | move focus (−10s / +30s) or scrub with hold |
| PlayPause | toggle pause | toggle pause |
| Up / Down | show overlay focused on Play/Pause | move focus / hide on Down from bottom |
| Back | stop playback (today) | hide overlay |
| Home / power / app switch | unchanged (compositor; session stops) | same |

## Holds and feedback

- Left/Right held: after 420 ms, repeat seek every 150 ms in 10 s steps with an accumulating
  target; send coalesced seek requests and show `→ 12:34`.
- Pause/seek show a 900 ms confirmation toast (`Paused`, `+10 s`) so the action is legible even
  before the plane reflects it.
- Errors from control calls show a quiet inline note (`Couldn't pause`) and never stop playback.

## Milestones

- **P0 (done)** — discovery of `UriSession` / `UriProbe` / `UriMedia` surfaces and the compositing
  rule (app surface above plane, transparent buffer).
- **P1** — `UriSession` control API + unit tests (no UI).
- **P2** — `app/src/controls.rs` overlay drawn through `Painter`, commit/revert transparent frames,
  OK/Left/Right/Back/PlayPause mapping; host clippy + armv7 link check; on-TV proof with a direct MP4.
- **P3** — hold-to-seek, scrub hints, pause badge, buffering feedback.
- **P4** — episode/title strip polish, audio track and subtitle controls, next-episode CTA at EOS.
- **P5** — Magic Remote pointer hit-testing on overlay buttons (see `MAGIC-POINTER.md`).

## Risks / open questions

- The service's `seek` argument unit is already exercised by the probe's drive variant; confirm
  on the TV that `pause`/`seek` from an app-owned session (not load-time) keep the plane alive.
- `Painter` currently assumes an opaque cleared frame; overlay blending over the plane must be
  checked for alpha fringing and swizzle (frame probes on the TV, not the simulator).
- Frame pacing: overlay swaps only while visible; ensure `request_frame` is not needed for the
  exported window's compositor (the S2 loop never requested frames).
