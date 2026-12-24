# S2 — playback runbook

Gate question: [SPIKES.md](SPIKES.md#s2--playback-the-gate). Status: runbook, verdict pending.
Written 2026-12-20 on `docs/s2-playback-runbook` (base `409c1ef`). Research only: no
production code changed. Paths are repo-relative unless they start with `webos-wayland/`
(`C:\Users\mostafa\dev\webos-wayland`, checked at `37505f3`).

## 0. Implementation status (2026-12-23)

The harness in §3 is implemented: `NUVIO_S2=<url>` on the `nuvio` binary swaps the interface
for the URI probe against the Wayland-exported window (`app/src/s2.rs`). `NUVIO_S2_VARIANT=atload`
(default), `drive`, `late` or `none` selects the probe variant; the URL's `.m3u8` path chooses
`Kind::Hls`, anything else `Kind::Direct`. The window claims `_WEBOS_ACCESS_POLICY_KEYS_BACK` and
`webos-wayland` is pinned to `d660010` (evdev 412 aliases to `RemoteKey::Back`).

- `crates/platform-webos/src/webos/video_plane.rs`: `install_exported_window(id, place, destroy)`
  makes `vp_mode` answer `VP_EXPORTED` before the SDL probe, returns the app's id from
  `vp_create_window`, and routes `vp_place`/`vp_destroy_window` to the callbacks. `video_sink`'s
  `feed-sink`-only imports are gated so the URI-only feature set compiles.
- `app/Cargo.toml` under `wayland`: `nuvio_os`, `nuvio_play_uri` (`devtriggers` for the probe
  modules), `nuvio_platform_webos` (`default-features = false`, `uri-transport` + `devtriggers`; no
  `feed-sink`, so no `sf_*` C symbols). `app/build.rs` adds `luna-service2`, `glib-2.0`,
  `wayland-client` to the ARM link list.
- Log lines go to the event log (`nuvio_base::eventlog`): `s2: start …`, `s2: window id=…`,
  `s2: settle …`, the driver's `uriprobe:` lines and summary, `s2: done … log=<path>`.
- No tv run yet; verdict still pending. The CI armv7 link is the first check that the new three
  libraries and the no-feed graph link cleanly.

## 0.1 On-TV results (2026-12-24, rooted OLED65B4PUA, webOS 9.2.4)

Harness build `c751034` installed via CI IPK and run directly with `NUVIO_S2` on the TV.

- **R4 solved (c751034):** the Starfish video plane composites **below** the app surface. The
  first run had audio + black screen; clearing the committed buffer with alpha **0**
  (`glClearColor(0,0,0,0)`) lets the hardware plane show through. No further layering work needed.
- **Direct (a) pass:** 1080p H.264/AAC MP4 (`Jellyfish_1080_10s_5MB.mp4`, `test-videos.co.uk`):
  `load=ok playing=yes currentTime_advanced=yes window=exported`; pause froze, resume played, EOS
  at 10.3 s (seek missed only because the clip is 10 s and Drive seeks +20 s).
- **HLS (b) pass:** Mux Tears of Steel `tos_ismc/main.m3u8` (TS, 1920x800): `load=ok playing=yes`;
  drive pause froze, resume, seekDone. The only error was `error:600` after Drive's
  `selectTrack type=text` on a stream with no matching subtitle.
  - Apple `img_bipbop_adv_example_fmp4/master.m3u8` (fMP4) and `bitmovin hevc TS` also loaded and
    played. Mux `x36xhzz.m3u8` did not send `loadCompleted` within the 20 s load timeout; Apple
    `adv_dv_atmos/main.m3u8` returned `error:1000` on `load`.
- **4K HDR pass:** generated 3840x2160 HEVC Main10 10-bit clips served over LAN
  (`so`/`res` unset, `NUVIO_S2_VARIANT=atload`):
  - HDR10 (PQ, BT.2020): `videoInfo width=3840 height=2160 frameRate=23.976 hdrType=HDR10`.
  - HLG (arib-std-b67): `videoInfo width=3840 height=2160 frameRate=23.976 hdrType=HLG`.
  - Dolby Vision profile 8.1: `videoInfo width=3840 height=2160 frameRate=24 hdrType=DolbyVision`.
    Mux details: RPU from `dovi_tool generate` (profile 8.1, CM V40) injected into the HDR10
    HEVC; MP4 carries `dvvC` (profile 8, level 6, rpu+bl, compatibility 1) and uses the `hvc1`
    sample-entry tag. **`dvh1` was rejected with `error:204`**; `hvc1` + `dvvC` loaded, played,
    and was confirmed on-screen/sound by the user ("all good").
- **Dolby Atmos pass:** Apple `adv_dv_atmos` English E-AC-3 JOC (5.1, `Dolby Digital Plus + Dolby
  Atmos`) muxed with the 4K DV video (20 s, looped to 80 s): played and sounded with
  `hdrType=DolbyVision`; brief initial buffering then smooth.
- **Not started:** ClearKey / DRM (`(c)`, no code path or service DRM input), Feed route (B5),
  DASH (B6).

## 1. Goal and verdict criteria

The sink must play what Nuvio's sources serve, through the webOS 5+ exported-window path:

- **(a)** direct progressive HTTP, mp4 H.264 + AAC
- **(b)** HLS (`m3u8`)
- **(c)** ClearKey-protected stream

A case **passes** only when all of these hold:

- The service answers `load` with a `mediaId`, then `loadCompleted`, then `playing`. The
  summary tokens are `load=ok playing=yes currentTime_advanced=yes window=exported`
  (`crates/play-uri/src/backend.rs:122-124`).
- `currentTime` advances at least 10 s of media time.
- A tester sees a full-frame picture at 1920×1080 (`EXPORTED_CANVAS`, `backend.rs:214`) with
  sound. The probe cannot see the plane (`crates/play-uri/src/uriprobe.rs` header: "the
  tester's eyes are the verdict").
- For (a) and (b), controls work (`Variant::Drive`, `uriprobe.rs:94`): pause freezes, +30 s
  seek lands, audio ok (`backend.rs:125-127`). Controls are not needed for a smoke run.

A case **fails** on a refused load, an error event, no `loadCompleted` within
`LOAD_TIMEOUT_MS`, a stalled `currentTime`, or a black plane with sound.

Verdict mapping:

- (a) and (b) pass on the URI route: S2 passes for direct and HLS. Product admission is still
  governed by `EXPORTED_STRATA` (`backend.rs:145-207`): majors 5, 10 and 11 are admitted on
  tester evidence, 6–9 are bracketed, all others play Standard. The probe bypasses
  `product_binding`, so a probe pass on another major is evidence, not admission.
- (a) or (b) fail on the sink: take the fallback in §5.4 (ARCHITECTURE.md Known gap 1).
- (c): no code exists in the repo (grep for clearkey/CENC/EME finds nothing in `crates/` or
  `engine/rust-modules/`). No verdict until the service's DRM input is known (R7).

## 2. Handoff architecture

Each step is file:line at `409c1ef`.

**Step 1 — window and export (webos-wayland).**

- `Connection::create_window` (`webos-wayland/src/connection.rs:489`). Create a GL context and
  call `swap_buffers` once so a buffer is committed (`webos-wayland/examples/exported.rs:58-61`).
- `Connection::export_window(&window, ExportedType::VideoObject)` (`connection.rs:568-612`)
  returns an `ExportedWindow` that owns the `wl_webos_exported` object.
- The `WindowIdAssigned` event stores the id in `Arc<Mutex<Option<String>>>`
  (`connection.rs:399-409`). `ExportedWindow::window_id()` returns it
  (`webos-wayland/src/exported_window.rs:93`). The id arrives only after a commit and a
  dispatch (`webos-wayland/docs/ARCHITECTURE.md:31-35`).
- `Drop` destroys the export (`exported_window.rs:159-163`).
- Recorded TV result: `_Window_Id_1` (`webos-wayland/docs/ARCHITECTURE.md:147-149`). This
  runbook takes that from the doc and did not re-run it.

**Step 2 — id into the video plane (`crates/platform-webos/src/webos/video_plane.rs`).**

- `vp_mode()` (`:227-242`) returns `VP_EXPORTED` only when the SDL symbols
  `SDL_webOSCreateExportedWindow` and `SDL_webOSSetExportedWindow` resolve via `RTLD_DEFAULT`
  (`:195-217`). The result is cached in `MODE` (`:116`, `:240`).
- `vp_create_window()` (`:274-295`) calls the SDL create and copies the id into the static
  `WINDOW_ID` (`:258-259`, `:286-292`). Its doc comment says it must run before Load, because
  the id travels inside `option.windowId` (`:270-273`).
- `vp_place()` (`:315-346`) calls the SDL set. `vp_destroy_window()` (`:348-355`) calls destroy.

**Step 3 — the sink.**

- `DisplaySink` (`crates/os/src/tv/sink.rs:95-116`) is implemented by `StarfishSink`
  (`crates/platform-webos/src/webos/video_sink.rs:226-274`). `window_mode` delegates to
  `vp_mode` (`:230-231`). Create, place and destroy delegate to `vp_*` (`:248-273`).
- `VideoSink` (`sink.rs:179-238`) is implemented by `StarfishSink` (`video_sink.rs:124-222`).
  Its `sf_*` verbs are C-only today (`video_sink.rs:44-63` declares them extern;
  `engine/src/starfish.c:323` onward defines them).

**Step 4a — URI route (com.webos.media). This is the route that takes a URL.**

- `UriSession::open` (`crates/play-uri/src/uriprobe_drive.rs:95-164`) creates the window when
  `sink.window_mode() == VP_EXPORTED` (`:114-121`) and places it at 1920×1080 (`:150-152`).
  It then sends Start.
- `session_io::create_exported_window` (`crates/play-uri/src/session_io.rs:85-88`) copies the id.
- `backend.rs:538-546`: for `Binding::Exported`, create the id and call `place_window`.
  `backend.rs:~983` passes the id into `UriCall::Load`.
- `uri_protocol::build_load` (`crates/play-uri/src/uri_protocol.rs:101-125`) writes
  `{"uri":U,"type":"media","payload":{"option":{"appId":A,"windowId":W[,adaptiveStreaming][,subtitle]}}}`.
- The transport refuses a plain `call("load")` (`crates/platform-webos/src/webos/ls2/uri.rs:119-121`).
  Load goes through `call_guarded` (`:125-134`) with the URL authorization guard.
- Sequence: register → load → reply `mediaId` → subscribe → `loadCompleted` → play →
  `playing` → `currentTime` (`uriprobe.rs` header). The 5.x path has no ACB steps
  (`backend.rs:538-546`).

**Step 4b — Feed route (our own demux, buffer push).**

- `native_executor.rs:2411-2433` (`with_window_id`) splices `,"windowId":"<id>"` after
  `"appId"`. It runs on every payload variant at `:2624-2625`.
- The `sf_*` verbs are C (see Step 3).
- Feed's HLS parser is PMS-only (`crates/play-feed/src/hls.rs:1-7`, R8).

**Step 5 — hardware plane and UI overlay.**

The compositor places the exported surface on the video plane. The UI is a separate fullscreen
window (`app/src/wayland.rs:29-30`). Nothing in-tree establishes whether the UI window must
clear its opaque region or sit beside the video. `platform-webos` has opaque-region glue,
written for the SDL shell (`crates/platform-webos/src/system.rs:40`, `:384`). See R4.

**Ordering constraint:** create → commit → dispatch until the id is set → Load (with id) →
place → play. Destroy the window only after unload and close.

## 3. Proposed S2 test program

**Shape.** An env-gated mode in the existing `nuvio` binary: `NUVIO_S2=<url>`, alongside the
`NUVIO_PROBE` pattern (`app/src/wayland.rs:51`). A second binary would need changes to
`xtask` and CI: `xtask ipk` packages only the `nuvio` binary (`xtask/src/ipk.rs:24-46`), and
CI uploads only `target/ipk/*.ipk` (`.github/workflows/native-webos.yml:76-81`). The env-gated
mode needs neither change.

**Steps.**

1. `prepare_env()` (`app/src/wayland.rs:104`), `Connection::connect`, `create_window` (fullscreen),
   `roundtrip`, `GlContext::new`, one `swap_buffers`. Same as `webos-wayland/examples/exported.rs:47-61`.
2. `connection.export_window(&window, VideoObject)`. Loop `poll_event` for up to 5 s until
   `window_id()` is `Some`. Log `s2: window id=…`.
3. Install that id into the video plane (change 3 below). This happens **before** anything
   reads `vp_mode()`.
4. Build a `DriverConfig` (`uriprobe_drive.rs:43-62`):
   - `variant`: `Drive` for the matrix, `AtLoad` for a smoke run;
   - `kind`: progressive or HLS;
   - `url` and `authorize_url` (accept only the env URL);
   - `app_id` (`APPID`, default `space.nuviors.webos`, `wayland.rs:15`);
   - `firmware` read from device info;
   - `transport`: the ls2 `Transport` (feature `uri-transport`);
   - `sink`: `StarfishSink`;
   - `log`: the eventlog;
   - `plane`: a `static PlaneOwner` (`crates/os/src/tv/plane.rs:793-811`, const `new`).
5. `UriSession::open(cfg, mt)`. Each frame, call `poll` (`uriprobe_drive.rs:244`) and
   `advance` (`:254`) until `is_done()`. On remote BACK or after 90 s, call `stop`, then
   `release(mt)` (`:551`).
6. Keep the `Connection` and `ExportedWindow` alive until release completes. Then drop them and
   `exit_now(0)` (same pattern as `wayland.rs:94-97`).

**Smallest code changes (described, not implemented).**

1. **`app/Cargo.toml`.** Under the `wayland` feature, add `nuvio_platform_webos`
   (feature `uri-transport`) and `nuvio_play_uri`. Today the app depends only on base, gfx,
   machine, ui and shell-sdl (`app/Cargo.toml:17-22`).
2. **`app/build.rs`.** The TV link list gains `luna-service2`, `glib-2.0` and `wayland-client`.
   The file header already says to add these when `platform-webos` joins the graph, and
   `engine/Makefile:474-475` has the same set. Do **not** add `-lplayerAPIs -lpf-1.0` for a
   URI-only pass. libAcbAPI stays dlopen'd.
3. **`crates/platform-webos/src/webos/video_plane.rs`.** Add an install point:
   - a `static` holding the id bytes plus `place` and `destroy` fn pointers, in the style of
     `SdlFns` (`:103-107`);
   - `pub unsafe fn install_exported_window(id, place, destroy)`, which copies the id into
     `WINDOW_ID` and sets the static;
   - in `vp_mode()` (`:227-242`), return `VP_EXPORTED` before the SDL probe when installed;
   - in `vp_create_window()` (`:274-295`), return the installed id without the SDL call;
   - in `vp_place()` (`:315-346`) and `vp_destroy_window()` (`:348-355`), dispatch to the
     installed fns when present.
   About 50 lines. The `acb_*` verbs and the SDL path are unchanged. The `ExportedWindow`
   itself stays in app code, because it owns the wl object.
4. **`app/src/s2.rs`** (new), plus a branch in `app/src/wayland.rs:21-98` on `NUVIO_S2` before
   the frame loop. Do step 2 above **before** `UriSession::open`. Then `create_window` returns
   the installed id at once. A blocking pump inside the sink call is not needed, because
   `session_io::create_exported_window` is synchronous (`session_io.rs:85-88`) and
   `DisplaySink::create_window` takes only `&MainThread` (`os/src/tv/sink.rs:104`).
5. Cargo.lock will change for the new workspace edges. Expected, not a design change.

No `xtask` or CI changes.

## 4. Test matrix

Route: **U** = URI (com.webos.media), **F** = Feed. Run top to bottom. Stop a family at its
first hard fail and record the log tokens.

| ID  | Source                                | Container / codec                | Seek        | Audio                | Subs                | Route, variant | Pass signal                                                          | Status |
| --- | ------------------------------------- | -------------------------------- | ----------- | -------------------- | ------------------- | -------------- | -------------------------------------------------------------------- | ------ |
| A1  | direct HTTP, 200, Range               | mp4 / H.264 Main + AAC-LC stereo | +30 s, −10 s | 1 track              | none                | U, Drive       | load→loadCompleted→playing; seek hit; pause froze; picture + sound   | not run |
| A2  | direct, 302 redirect chain (debrid-style) | mp4 / H.264 + AAC           | +30 s       | 1                    | none                | U, Drive       | as A1; service follows redirects                                     | not run |
| A3  | direct                                | mp4 / H.264 High 10              | —           | 1                    | none                | U, AtLoad      | as A1 (HW decode may refuse; that is a result)                       | not run |
| A4  | direct                                | mp4 / HEVC Main10                | —           | 1                    | none                | U, AtLoad      | as A1                                                                | not run |
| A5  | direct                                | mkv / H.264 + AAC                | +30 s       | 1                    | none                | U, Drive       | as A1                                                                | not run |
| A6  | direct                                | mp4 / H.264 + AC3 5.1            | —           | 1                    | none                | U, AtLoad      | sound present (passthrough or decode)                                | not run |
| A7  | direct                                | mp4 / H.264 + DTS                | —           | 1                    | none                | U, AtLoad      | expected refuse → S3 (audio transcode)                               | not run |
| A8  | direct                                | mp4 / H.264 + AAC                | +30 s       | 2+ tracks, switch    | none                | U, Drive       | SelectTrack → audio=ok, matched by sourceInfo (`backend.rs:445-446`) | not run |
| A9  | direct                                | mp4 / H.264 + AAC                | +30 s       | 1                    | embedded subs       | U, Drive       | subtitle show via setSubtitleEnable (`uri_protocol.rs:305`)          | not run |
| A10 | direct                                | mp4 / H.264 + AAC                | +30 s       | 1                    | none                | U, Late        | does 5.x need windowId at load? (`setWindowId`, `uri_protocol.rs:258`) | not run |
| B1  | HLS VOD                               | TS / H.264 + AAC                 | +30 s       | 1                    | none                | U, Drive       | as A1                                                                | not run |
| B2  | HLS VOD                               | fMP4 (EXT-X-MAP) / H.264 + AAC   | +30 s       | 1                    | none                | U, Drive       | as A1                                                                | not run |
| B3  | HLS master, ABR ladder                | TS / H.264                       | —           | 1                    | none                | U, AtLoad (bps unset) | as A1, ladder chosen by service                             | not run |
| B4  | HLS with AES-128 (EXT-X-KEY)          | TS / H.264                       | —           | 1                    | none                | U, AtLoad      | key fetched and decrypted by service? (R7)                           | not run |
| B5  | PMS-shaped growing HLS                | TS / H.264 + AAC                 | —           | 1                    | none                | F              | regression baseline; the only shape `hls.rs` accepts                 | not run |
| B6  | DASH MPD                              | fMP4 / H.264 + AAC               | —           | —                    | —                   | U              | no route defined yet; source needed                                  | not started |
| C1  | ClearKey CENC MP4                     | H.264 + AAC                      | —           | 1                    | none                | U              | **blocked**: no DRM input in `build_load` (R7)                        | blocked |
| C2  | ClearKey HLS (SAMPLE-AES)             | —                                | —           | —                    | —                   | U              | **blocked** (R7)                                                     | blocked |

## 5. On-TV procedure and signals

### 5.1 Build

- **Local:** an arm64 Linux or macOS host (`docs/BUILD.md:46-58`). WSL x86_64 cannot cross-build
  for TV (`BUILD.md:7`). Run `cargo run -p xtask -- tv`, then `cargo run -p xtask -- ipk`.
- **CI:** the `tv` job in `.github/workflows/native-webos.yml:55-81` runs on `ubuntu-24.04-arm`,
  builds, packages, and uploads `nuvio-webos-ipk`. No change needed; the S2 build is the same IPK.
- `xtask tv` builds `--workspace --exclude xtask --target armv7-unknown-linux-gnueabi --features nuvio-app/wayland`
  (`xtask/src/tv.rs:150-160`).
- Install as for M3. `ARCHITECTURE.md:104-105` lists `xtask deploy` (scp + `dev/install`).
  Confirm it exists in this checkout before relying on it.

### 5.2 Run (on the TV, by the user)

- Set `NUVIO_S2=<url>` in the environment of a **direct run** of the installed binary, as the M3
  probe was run (`ARCHITECTURE.md:33`). A luna launch without env is still unverified
  (`ARCHITECTURE.md:33`).
- Controls in `Drive`: the remote's OK, Play/Pause and Left/Right. Remote keys are wired on the
  Wayland path (`ARCHITECTURE.md:33`).
- Read the eventlog (`crates/base` eventlog). Grep for `s2:` and `uriprobe:`.
- Note time to first frame, and whether sound and picture start together.

### 5.3 Signals

**Pass indicators (all):**

- `s2: window id=_Window_Id_1`, or any non-empty id (new line).
- `uriprobe: t=0 window id=…` (`uriprobe_drive.rs:151`) and `uriprobe: … window placed src=1920x1080 rv=…` (`:236`). Do not assume a value for `rv`.
- A load reply with `mediaId`, then `loadCompleted`, then `playing`.
- `currentTime` advancing. Summary tokens `load=ok playing=yes currentTime_advanced=yes window=exported` (`backend.rs:122-124`).
- Drive tokens `pause=froze`, `seek=hit`, `audio=ok` (`backend.rs:125-127`).
- Eyes: full-frame picture and sound.

**Fail indicators:**

- `s2: window id=none` or `uriprobe: … window id=none (the television refused to create one)` (`uriprobe_drive.rs:119`).
- `vplane: NONE` (`video_plane.rs:219`) or `vplane: SDL_webOSCreateExportedWindow returned NULL` (`:283`). These come from the SDL path. With the install in place they should not appear.
- `windowId: … NOT spliced` (`native_executor.rs:2425`). Feed route only.
- A load or subscribe error with `errorCode` (parsed at `uri_protocol.rs:412-413`).
- `timeout:<phase>` from the probe machine.
- `ls2uri:` transport errors.
- **Black plane with sound and advancing `currentTime`:** the exported surface is not reaching
  the hardware. Suspect layering (R4) before the codec.

### 5.4 Fallback (local transmux origin)

**Trigger:** a row fails on the sink with a service error or refusal, or a row is black with
sound and R4 is ruled out.

**Procedure:**

1. On a dev host, cross-build ffmpeg using the S3 pattern (`ci/build-ffmpeg.sh` in the
   engine snapshot, SPIKES S3).
2. Remux the source. For codec-level refusals, transcode audio (S3). Otherwise remux to HLS
   fMP4 or TS, or to mp4 with faststart.
3. Serve the output on a local HTTP origin with Range support.
4. Point the same **U** route at `http://127.0.0.1:<port>/…`. First confirm the media service
   can reach the app's loopback (R12).
5. Re-run the matrix rows.

The fallback is a route change, not a sink change. It does not alter the verdict on the
original source.

## 6. Risks and unknowns

- **R1. ACB vs exported dispatch.** On 5.x the URI backend takes the `Binding::Exported` path,
  which has no ACB steps (`backend.rs:538-546`). The ACB bind gate requires `VP_ACB`
  (`crates/play-uri/src/acb_bind.rs:384`). Whether the service needs an ACB descriptor on 5.x
  is not measured. The `AcbDass` and `AcbControl` variants run only on ACB displays
  (`uriprobe.rs:94-96`).
- **R2. Id lifecycle.** The id is set asynchronously (`webos-wayland/docs/ARCHITECTURE.md:31-35`).
  `create_window` is synchronous (`session_io.rs:85-88`). `Drop` destroys the export
  (`exported_window.rs:159-163`), so the `ExportedWindow` must outlive `release`.
- **R3. `vp_mode` caches.** `MODE` is computed once (`video_plane.rs:116`, `:228-240`). An
  install after the first call is silently ignored and the mode stays `VP_NONE`. Install
  before `UriSession::open`.
- **R4. Layering and opaque region.** The relation between the exported surface and the UI
  window is not established in this repo. Relevant glue: `system.rs:40`, `:384`.
- **R5. Audio track switching.** The URI route matches tracks by `sourceInfo` and fails closed
  (`backend.rs:445-446`). The 5.6.2 row records that a four-track switch failed before
  issue #1665 (`backend.rs:152-154`). Test A8 is required.
- **R6. Seek.** The URI route seeks through the service's `seek` (`uri_protocol.rs:297`). The
  Feed route uses `NativeSeek` on webOS 5+ (`crates/play-feed/src/seek.rs:191`). S2's seek
  evidence applies to the URI route only.
- **R7. ClearKey.** No code path, no key delivery, and no DRM field in `build_load`
  (`uri_protocol.rs:101-125`). Whether `com.webos.media` accepts ClearKey is unknown. The Feed
  route has no CENC decrypt. Needs LG documentation or a probe run. The verdict stays pending.
- **R8. HLS on Feed.** `hls.rs` rejects EXT-X-KEY, byte ranges, fMP4 maps and
  discontinuities (`crates/play-feed/src/hls.rs:1-7`). Generic HLS is reachable only through U
  or the transmux fallback.
- **R9. Firmware gating.** Product admission follows `EXPORTED_STRATA` (`backend.rs:110-111`,
  `:145-207`). A probe pass on majors 6–9 or 12+ is not admission. The TV's webOS major is not
  recorded in this repo; read it before the run.
- **R10. Link: `sf_*` symbols.** `video_sink.rs:44-63` declares `sf_*` extern. They are defined
  only in C (`engine/src/starfish.c:323` onward). `engine/src/video_plane.c` is superseded by
  `video_plane.rs` (`video_plane.rs:1-2`). Whether a URI-only binary links depends on whether
  the `VideoSink` vtable for `StarfishSink` is reachable. Check on the first `xtask tv` build.
  If it fails: stub the symbols or compile `starfish.c`.
- **R11. Link libraries.** `luna-service2`, `glib-2.0` and `wayland-client` must be added
  (`app/build.rs` header; `engine/Makefile:474-475`). `libplayerAPIs` and `libpf-1.0` are needed
  only for Feed.
- **R12. Loopback reachability** of the local origin from the media service is unknown.
- **R13. Evidence provenance.** The `_Window_Id_1` result is recorded in
  `webos-wayland/docs/ARCHITECTURE.md:147-149`; this runbook did not re-run it. The pinned rev
  `6eb4744` (`app/Cargo.toml`) contains `src/exported_window.rs`, checked with `git cat-file`.
  The local checkout is at `37505f3`, which is newer.
- **R14. Crates vs engine.** What is in `crates/`: `play-uri` (URI backend, ACB bind, probe
  machine and driver, session_io), `play-feed` (feed pump, native_executor, FFmpeg demux in
  `ff.rs`, PMS-only `hls.rs`), `playback-contract` (types), `os` (sink, uri and plane traits),
  `platform-webos` (StarfishSink, video_plane, ls2 transport), `media-codecs` (FFmpeg dlopen)
  and `net`. What is only in `engine/`: `rust-modules/media` (Plex player, route, ABR under
  `abr/`), `appkit` (HUD, track menus), `dev/uri_product.rs` (product glue; triggers
  `plxnative-uriprobe`, `plxnative-uridev`, `plxnative-uriexported`, `dev.rs:207-219`) and
  `engine/src/starfish.c`. The app's dependency graph does not yet include `play-uri`,
  `play-feed` or `platform-webos` (`app/Cargo.toml:17-22`). The env-var trigger in §3 avoids
  depending on the engine's trigger prefix.
