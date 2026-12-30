# Tizen feasibility: native Nuvio on Samsung Tizen TVs

Research date: 30 December 2026. Status: **research only — no Tizen code exists in this repository.**
References were read for evidence, not adopted as dependencies:

- [TizenForge](https://github.com/TizenForge): `platform` (`tizenforge-app`, `-window`, `-media`, `-system`, `-graphics`, …), `loader`, `tizenforge` CLI, docs under `platform/docs` and `loader/docs`.
- [plyn-tv/plyn](https://github.com/plyn-tv/plyn): `docs/tizen.md`, `tizen/host` (C# `.NET` host + `PlxPlayer.cs`), `tizen/build-sdl.sh`.
- [iqui27/nuvio-native-legacy](https://github.com/iqui27/nuvio-native-legacy): a separate C native Nuvio-style TV client whose Tizen 6+ `.tpk` is reported working on retail TVs.
- [NuvioMedia/NuvioTVSmart](https://github.com/NuvioMedia/NuvioTVSmart): the existing official JS app already ships a Tizen 3+ `.wgt`.

No Samsung TV or Tizen emulator was available for this investigation. Every device-side statement below is someone else's measurement, marked with its source. Our own conclusions are marked as estimates.

---

## 1. Bottom line

**Feasible. Not a quick second build target. Most of Nuvio's Rust is portable, but the platform shell and playback need a real port.**

| Question | Answer |
|---|---|
| Can Rust run as a normal Tizen TV app? | Yes. A `.tpk` with a small `.NET` host (Tizen 4+) loads a Rust `cdylib`; Tizen 3 uses a native host. TizenForge proves the mechanism on a Tizen 7.0 S90C. `plyn` uses the same hosted-library principle. |
| Does our UI reuse? | Mostly yes. `nuvio_gfx` is GLES2/EGL and our screenshot path knows both ARM and EXT framebuffer-fetch variants; `nuvio_ui`, `nuvio_machine`, `nuvio_data`, history/library/skip/prefs are platform-neutral. |
| What is the biggest non-playback cost? | **Text is now portable.** `nuvio_gfx::text` renders with pure-Rust `fontdue` (SDL2_ttf removed), so Tizen only needs the font files. Optional RTL shaping still needs `libass-plx`. Remaining app work is the playback session trait (`UriSession`/`ControlState` are still webOS play-uri types) and platform paths in `app/src/platform.rs`. |
| What is the biggest risk? | **Playback parity.** Our webOS path delegates demux/decode/subtitle rendering to Starfish. Tizen's native `Player` plays HTTP/HLS/DASH and has track APIs, **but draws no subtitles**; embedded text cues are delivered to the app to draw. MKV/Dolby Vision/DTS/TrueHD/PGS are hardware/API-dependent. |
| Target floor | Recommend **Tizen 6.0+ (2021+ TVs)** for native. Tizen 3–5 stay on the official JS `.wgt` (already supports Tizen 3+). TizenForge's crates target Tizen 6+ cleanly (`tizen80`, API 8); Tizen 4/5 workarounds are fragile. |
| First playable prototype | **1–2 weeks** with a Tizen TV/emulator available. |
| Usable Tizen v1 (browse + search + library + direct playback + controls + skip/next + settings) | **~6–10 weeks one developer**, ±50%. |
| Full playback parity (ASS/PGS/VobSub, DTS/TrueHD transcode, all container/codec cases, distribution) | **Another 4–8 weeks**, high uncertainty. |
| Recommendation | Do a **timeboxed Phase 0 spike** only after webOS stabilises, or when a Samsung TV/emulator is available. Target Tizen 6+, native `Player` route first, defer full subtitle/audio-transcode parity. Do not make native Tizen support a precondition for the webOS release. |

---

## 2. How Tizen TV apps actually start

### 2.1 Hosted model

Retail Tizen 4+ TVs start `.NET` packages (`type="dotnet"`), not arbitrary native executables. `plyn`'s host comment says a retail television refuses a native `capp` package. Both references use a tiny host that loads a Rust/C shared library:

- **TizenForge Loader**: package contains `TizenForge.Loader.dll`, `tfdotnet` (CoreCLR host using the TV runtime) and the Rust `cdylib`; `TizenForge.Loader.dll` maps it, calls `tizenforge_app_main`.
- **`plyn`**: own C# host (`PlxHost`) targeting `tizen80` (API 8 = Tizen 6.0), with `Tizen.NET` + DllImport of `libplx.so`; no Tizen Studio needed at app-dev time if built with Nix / Tizen.NET.Sdk.
- **Tizen 3**: native `capp` host (`tizenforge` provides `libtfhost.so`/`tfhost`).

Consequence: our current `nuvio` binary (`fn main() -> !`) must become a **library entry** under a Tizen feature. The app's own loop still runs; the host only owns lifecycle/start. `plyn` and TizenForge both run the Rust UI loop on a thread while the host forwards pause/resume/terminate.

### 2.2 Build target and toolchain

- TV is **32-bit ARM with the soft-float ABI**: TizenForge builds for `armv5te-unknown-linux-gnueabi` with `-C target-cpu=cortex-a15 -C target-feature=-soft-float`; glibc **2.24** for Tizen 4+, **2.20** for Tizen 3. `plyn` uses armv7/x86_64 variants for emulator vs retail and static SDL builds.
- TizenForge Loader supplies a Rust cross toolchain + linker and a Nix flake packaging function (`lib.nativeApp`). `plyn` uses a `.NET` build with Tizen.NET.Sdk and Tizen certificates.
- Our current CI builds ARM on GitHub `ubuntu-24.04-arm` with the webOS NDK. A Tizen job needs Nix (TizenForge route) or Tizen SDK/.NET (own host route) on x86_64 Linux; output is a signed `.tpk`.
- Exact toolchain risk: our workspace pins Rust 1.100.1; TizenForge's crates also target 1.100.1. Adding a second target/feature is straightforward; building static SDL/FFmpeg-like C dependencies for Tizen is the expensive part.

### 2.3 Signing, install, distribution

- Tizen TVs install only signed packages.
- **Developer Mode**: install via SDB / `tizenforge` / Apps2Samsung. Samsung certificates need a Samsung account. TizenForge's stock signing uses **public development certificates** (author cert expired July 2021; distributor is Tizen Studio's public signer). Anyone has the private keys, so any package with the same package ID can replace the app; untested on non-root TVs. `plyn` calls Apps2Samsung, which re-signs for the user's TV DUID. Distributor certs list at most 50 DUIDs; a self-signed distributor cert does not work; updates must use the same author certificate (`118,-12` otherwise).
- **Samsung store / TV Seller Office**: separate partner process, not covered by the references. Treat as out of scope until the app is stable; the realistic Tizen distribution is Developer Mode + Apps2Samsung/community catalog, matching the existing official JS WGT guidelines.
- `Nuvio native legacy` reports Tizen 9 packages can fail to launch from the TV menu but start via Apps2Samsung (suspected launcher window ordering); Tizen 6.0 (AU7000) worked. Plan for per-model launch testing.

---

## 3. Component reuse map

### 3.1 Note: webOS is not "SDL-free" either

The webOS TV build uses **no SDL in its dependency graph**: `app/src/wayland.rs` runs over `webos-wayland`; `--no-default-features --features wayland` keeps the desktop `nuvio_shell_sdl` crate out, `app/build.rs` links no SDL on armv7, `nuvio_gfx::text` is pure Rust (`fontdue`), `nuvio_gfx::gpu_timer` resolves GL through `dlsym`, and `nuvio_base` heartbeat/surface no longer call SDL. SDL2 remains only for the desktop simulator's window, and `platform-webos`'s legacy SDL-shell hooks are behind its optional `sdl-shell` feature (off in the TV build). Earlier revisions of this document described the SDL2_ttf linkage; that blocker is gone.

### 3.2 Component reuse map

| Nuvio component | Reuse on Tizen | What changes |
|---|---|---|
| `nuvio_data` (Cinemeta, TorBox, Comet, IntroDB) | **Full** | Only bring network transport; pure parsing and logic unchanged. |
| `nuvio_machine`, `nuvio_ui` (layout/focus/animation) | **Full** | Pure; no platform calls. |
| `nuvio_gfx` GLES2 renderer, shaders, atlas, image decode, libass caption run | **High, with caveats** | GLES2/EGL works on Tizen Mali; `gl_ARM_shader_framebuffer_fetch` exists on S90C, `straighten` already has ARM/EXT/copy variants. Verify shader compilation and texture limits on the target TV. Raw GL imports need to resolve from the TV's `libGLESv2.so.2`; TizenForge loads it with `RTLD_GLOBAL` for its glow context. |
| `nuvio_gfx::text` | **Done (pure Rust)** | Replaced SDL2_ttf with `fontdue` (`crates/gfx/src/text_backend.rs`); the existing `TTF_*`-shaped API and run/fallback compositor stay, and `nuvio_base::fontcov` still supplies coverage. No SDL2/SDL2_ttf/SDL_ttf needs to be bundled on Tizen; `libass-plx` remains optional for RTL/captions. |
| `nuvio_net` (libcurl via `dynlib!`) | **High** | Publish Tizen's `libcurl` SONAME list through `nuvio_base::dynlib::libraries()`; verify CA bundle/TLS and DNS. TizenForge's `tizenforge-http` is a precedent for libcurl working on Tizen. |
| `nuvio_base` paths/session/eventlog | **Medium (partly done)** | App-level TV paths are centralized in `app/src/platform.rs` (app id, cache root, stream URL and TorBox key candidates); `nuvio_base::paths` still holds generic runtime/app-dir discovery and env overrides. Add Tizen app-data candidates to `platform.rs`; keep `NUVIO_*` env overrides for the emulator. |
| `app` UI/logic (`lamplight`, `torbox_ui`, `library`, `history`, `skip`, `prefs`, `motion`, `cache`) | **High** | `app` now has a platform-neutral `input.rs` vocabulary and `platform.rs` path/id seam; `sim` (desktop SDL shell, `nuvio_shell_sdl` optional) is separate from `wayland` (TV), and an `tizen` feature can sit beside them. Remaining split: `controls.rs` still types its session as `UriSession`/`ControlState` from `play-uri`; add a neutral `PlaybackControl` trait + state model for Tizen. |
| `app::controls` | **Medium** | UI state machine and rendering reuse; `input.rs` (`RemoteKey`/`KeyState`) replaces `webos_wayland` types, but `UriSession`/`ControlState` are still webOS play-uri types and need a Tizen player session adapter. |
| `app::wayland` (window loop, magic pointer, exported window) | **Rewritten** | New Tizen window/event loop; `webos_wayland`/`nuvio_platform_webos` do not apply. Tizen pointer is mouse/USB, not Magic Remote; grab media keys differs. |
| `play-uri` / `platform-webos` / `play-feed` (Starfish, LS2, exported window, URI protocol) | **Replaced** | Tizen has no Starfish/LS2. New `platform-tizen` + `play-tizen` adapter around Samsung `libcapi-media-player.so.0` (`Player`) and, later, `EsPlayer`/FFmpeg feed. |
| `pkg` icons/fonts/splash | **Mostly reused** | Fonts transfer and are parsed by the pure-Rust `fontdue` rasterizer (no SDL_ttf); `.tpk` needs a `tizen-manifest.xml`/manifest metadata, Tizen icon, package ID, privileges (`internet`; avoid Partner privileges — they fail install on non-partner TVs). |

Rough share: the platform-dependent surface is small in lines but large in risk. The data layer, state machines, screens, skip/history/library/prefs logic, and most of the renderer are reusable.

---

## 4. Tizen platform details that affect our design

### 4.1 Window, graphics, compositing

- Tizen TV compositor is Wayland + Enlightenment extensions (`tizen_policy`). TizenForge `tizenforge-window`: 1920×1080 window, EGL via `khronos-egl` + `wayland-egl`, GLES through `glow`; remote keys arrive as evdev codes; the window reports `Visible/Pause/Resume/Redraw`; `request_frame_callback` paces frames.
- **Video plane below the UI**: both `Player` and `EsPlayer` render video on a hardware plane under the window; the UI must clear to alpha 0 over the video area and draw controls above it.
- **Critical retail gotcha (Plyn)**: a transparent/ARGB window made the TV's Smart Hub show through every alpha-0 pixel on a 2023 Tizen 9 set. Fix: make the window **opaque** and call Tizen's `tizen_policy.has_video` (`ecore_wl2_window_video_has`, public since Tizen 6.0); the compositor then inserts an alpha-0 copy rectangle that exposes the video plane without exposing apps below. Fallback is translucent only when the symbol is missing. Our current webOS design simply exports a transparent video window; Tizen needs this opaque-with-video policy and a straight-alpha correction pass over the bound plane (`plyn` measured video-plane mixing as straight alpha; our `gfx::straighten` is the equivalent mechanism, with ARM/EXT/copy variants).
- **Resolution/refresh**: S90C panel is 4K/120 Hz but the app surface is 1920×1080; no app-selected refresh rate; compositor gives ~59 fps / 20 ms cycles. Our 1080p canvas matches. TizenForge measured no UI buffer >8 bits per channel; HDR is a video-plane property, UI stays 8-bit SDR (our UI already draws 8-bit; our HDR overlay dimming must be re-evaluated).
- **Performance reference** (S90C, TizenForge ui-bench): custom GLES first frame ~0.35–0.64 s, ~6.3 ms CPU per frame, ~30 MB RSS in their card benchmark — our custom GLES renderer is the right architecture (not Slint/EFL needed).
- **Shaders**: our shaders target GLES2; TizenForge's Mali-G51 supports `GL_ARM_shader_framebuffer_fetch`; the Tizen emulator (YaGL) rejects some `#extension` constructs. Plyn had to split `fs_straighten` into fetch and copy files; our `gfx` already carries both. Still verify every shader compiles on emulator and retail TV, especially the straight-alpha pass and glass/frost shaders.

### 4.2 Input

- TizenForge map: **Back = key code 1 (`ESC`)**, unlike webOS evdev 412; arrows/OK/digits/color keys/media keys are standard evdev numbers (`play` 200, `pause` 201; color keys 59–62). Build a `tizen` key map into our `RemoteKey`/`nuvio_machine::Key` layer.
- TizenForge `Window::repeat_keys` gives first repeat after 400 ms, then 90 ms. Our own held-direction repeat exists in screens; avoid double repeat or pick one.
- Media keys: the TV's shell consumes Play/Pause unless the app grabs them (`Window::grab_keys` / TizenForge-style topmost key grab); without a grab the TV pops "Not Available". Plyn grabs media keys on the window surface; the grab dies with the surface.
- Pointer: TizenForge's pointer on S90C yields only `Enter` with position, no `Motion`; mouse support is experimental. No Magic Remote equivalent. Keep D-pad navigation primary; our pointer module is optional/disable on Tizen.
- On-screen keyboard: TizenForge has `Window::text_input` (Tizen IME). We already deliberately use our own D-pad letter grid, so no dependency.
- Home key / app switching: host gets `OnPause` / `OnResume`; Tizen can pause/kill background apps. Our app loop must wait without burning CPU and redraw immediately on resume (`Event::Redraw`).

### 4.3 Lifecycle, audio focus, services

- TizenForge `Application::wait` gives app launch/terminate/extension events; host waits on stop; `Application::exit` ends. Our loop needs to integrate with this event source or the host's wake mechanism (`Waker`) instead of a pure SDL/Wayland poll loop.
- **Audio focus**: TizenForge provides `AudioStreamPolicy` (`acquire_focus`/`release_focus`, `MediaEvent::AudioFocusChanged`); it must be applied to the player. `Nuvio native legacy` reports `AudioStreamPolicy` did **not** silence YouTube underneath and did not reliably restore audio on Tizen 6.0; `plyn` made focus handling a known risk. Test on the target set; fallback pause on app pause.
- **Screensaver**: TizenForge `screensaver::Hold` keeps the screen on; call on window creation/resume. Playback should hold while playing.
- **System services**: TizenForge provides preferences, app control, package info, system settings, locale, display brightness, HDR/AVOC queries. Our current direct webOS services (LS2, luna-send, exported window) all get Tizen adapters or are unnecessary.

### 4.4 Networking and storage

- TizenForge uses libcurl; our `nuvio_net` already dlopens libcurl with a platform SONAME table. Publish a Tizen `Libraries` entry (`libcurl.so.4` etc.) and verify `libssl`/CA path; currently our `Cinemeta`/`TorBox`/`Comet`/`IntroDB` fetches all go through `nuvio_net`, so this is one adapter, not per-screen work.
- Data/cache/history/settings/logs: currently write under `/media/developer/...` / `/tmp` fallbacks in `app/src/cache.rs`, `torbox_ui.rs`, `history.rs`, `library.rs`, `prefs.rs`. Need one Tizen app-data root (writable per-app directory; TizenForge `DirectoryInfo` / host passes state/payload dirs). `plyn` records launch payload/state dirs from `DirectoryInfo.Resource` and `DirectoryInfo.Data`; its image cache initially missed because it kept webOS paths — same trap for Nuvio.
- Fonts/assets: package fonts/icons/splash as package resources and resolve through the payload dir; keep `PLXNATIVE_APP_DIR`-style override for desktop tests.

### 4.5 Playback: native `Player` versus packet (`EsPlayer`) path

Our webOS playback uses `play-uri` (Starfish `com.webos.media` URI load, exported window, hardware plane, track select, subtitle enable). Tizen equivalents:

| Capability | `tizenforge-media::Player` / `libcapi-media-player` | `EsPlayer` / Plyn Feed |
|---|---|---|
| Input | HTTP URL/file; HLS/DASH adaptive variants (`adaptive_variants`, bandwidth range) | App demuxes and submits elementary stream packets; FFmpeg parse/remux |
| Video plane | Hardware plane under window via `set_display(resource_id, x,y,w,h)` | Same plane; experimental packet path |
| Positions/seek | `prepare_async`, `start/pause/stop`, `position`, `duration`, `set_position` | App clock/seek via packet stream |
| Audio tracks | `track_count/current_track/select_track/track_language`; audio focus via `AudioStreamPolicy` | App routes selected stream; FFmpeg/PCM |
| Subtitles | `track_count/select_track(TEXT)`; `player_subtitle_updated_cb` delivers **cues**; the **app draws them**; `set_subtitle_file` handles SubRip/SAMI/MicroDVD by cue callback | App draws via libass + PGS/VobSub decoders |
| Error/buffering | `PlayerError`, `PlayerBuffering` (percent), `PlaybackCompleted` | App-defined |
| HDR | TV selects HDR mode from stream; TizenForge AVOC reports SDR/HDR10/HLG/HDR10+; no app API to force HDR | Packet path forwards HDR metadata; app-side |
| Dolby Vision | Not reported by TizenForge; Samsung TVs are not generally Dolby Vision-capable; plan HDR10 fallback | Plyn built caps with `dv_first_picture`, `dv_matroska:false`; DV unverified |
| DRM | Tizen `player`/PlayReady/Widevine APIs exist in Tizen SDK, not bound by TizenForge; our ClearKey path is not implemented on webOS either | No DRM work shown |
| Gapless next | `player_set_next_uri` absent on S90C; next file has a gap | One EsPlayer can stream two |

**What this means for Nuvio**

1. **MVP Tizen playback = native `Player` + our own control overlay.** Reuse `NowPlaying`, controls UI, skip-intro data (`skip.rs` uses position/duration only), history updates, next-episode prefetch logic. Replace `UriSession`/`ControlState` source with a `TizenPlayerSession` bridging Tizen events (`PlayerPrepared`, `PlayerBuffering`, `PlaybackCompleted`, `PlayerError`, position poll ~250 ms) into the existing `ControlState`. Add `tizen` key enum and window backend. Expect 1–2 weeks of adapter work plus debugging on device.
2. **Subtitles are a real new subsystem.** Current Nuvio delegates all subtitle rendering to webOS. Tizen's native player renders nothing: Plyn measured that a default-flagged embedded subtitle shows no text, and embedded SubRip/ASS cues arrive through the callback for the app to draw (empty text/end-of-cue; tags stripped). We need:
   - cue text overlay rendering (our Painter can draw text; timing/duration/cue position; overlap/line wrapping);
   - external SRT/SAMI via `set_subtitle_file` or our own parser;
   - embedded text track selection mapped to Tizen track indices (languages only available via `track_language`; Plyn found selecting a non-current text track in READY was ignored on one Tizen 10 TV until PLAYING — a 4–5 ms seek at PLAYING fixed it; “current track” state must be tracked);
   - ASS styling/fonts, PGS/VobSub bitmap subtitles → libass + bitmap decode, high effort; defer.
3. **Audio codecs.** TizenForge measured on S90C that the TV cannot decode DTS or TrueHD through `Player` (error `-26476498`) and lacks FLAC in the native player. `AudioDecoder` decodes DTS/TrueHD/FLAC/ALAC/Vorbis on CPU via a private TV FFmpeg, but that path requires `EsPlayer` to submit PCM; object-based Atmos cannot be preserved when transcoding to PCM. AC-3/E-AC-3 pass through/are decoded; Atmos over E-AC-3 works when the receiver/TV supports it (TizenForge kernel log evidence). Nuvio's Comet sources commonly offer DTS/TrueHD MKVs. For Tizen v1: filter/warn on unsupported audio, prefer AC-3/E-AC-3/AAC streams, or add an audio-transcode path later.
4. **Codecs/containers.** TizenForge's S90C observations: H.264/HEVC/VP9/AV1 hardware, HDR10/HDR10+; Plyn's retail probe passed H.264, HEVC, HEVC Main10 HDR10, AV1, VP9, AAC, AC-3, E-AC-3, PCM on an EsPlayer probe (no picture/audio confirmed); emulator fails AV1 and audio (no audio device). `Player` on outright unsupported codecs returns errors; our Detail sheet already has error states. Test the actual Comet top sources on a target TV; do not assume MKV/DTS/DV works.
5. **Stats for nerds.** Our current stats panel reads Starfish `videoInfo`/`streamingInfo`. Tizen `Player` gives video size, adaptive variants, buffering; decoder/bitrate details are not exposed identically. A reduced Tizen stats panel (resolution, buffer %, variants, position) is reasonable; full parity is not available without instrumentation.
6. **Skip/next episode.** `skip.rs` is pure logic and ports; `next` prefetch uses data layer and cache. `PlaybackCompleted`/EOS must be mapped to `PlayEnd`; next-episode autoplay has a gap because Tizen `Player` lacks gapless next on the S90C. Fine for v1.
7. **Plyn's full Feed route** (`EsPlusSink`: FFmpeg demux/remux, libass, PGS/VobSub, DTS/TrueHD PCM, HLS/transcode) is the reference for full parity but is a large C/FFmpeg cross-build (Plyn's TPK is ~26 MB) and requires deep unbounded runtime work. Do not include it in the first Tizen plan.

### 4.6 Tizen version and model support

- Active Tizen TV generations: 2018 Tizen 4.0, 2019 5.0, 2020 5.5, 2021 6.0, 2022 6.5, 2023 7.0, 2024 8.0, 2025+ 9/10. TizenForge platform has feature gates `tizen-5.0` … `tizen-10.0`, but its tests ran **only on one S90C (Tizen 7.0)**.
- Plyn tested on a Windows Tizen 10.0 emulator and a limited retail set (2023 UA65CU7700 reported Tizen 9.0, 2025 QN65S85FAFXZC Tizen 10.0); video/audio/subtitle findings are partial.
- `Nuvio native legacy` reports Tizen 6.0 (AU7000) works, Tizen 9 launch menu issues via Apps2Samsung, Tizen 4/5 needs an in-memory `.so` loader because UEP blocks loading app `.so` files.
- Recommendation: support **Tizen 6.0+** natively (Tizen 6/6.5/7/8/9/10 matrix), keep Tizen 3–5 on the JS WGT. Avoid promising all Samsung models without test coverage. A retail Tizen TV (ideally one per major generation) or Tizen Studio emulator is mandatory before claiming support.

---

## 5. Work breakdown and estimates

One experienced Rust/TV developer, assuming a working Tizen TV/emulator and signing access. Ranges are estimates, not measured; ±50%.

| Workstream | Includes | Estimate |
|---|---|---:|
| **T0. Build, package, CI** | Minimal `.tpk` host (TizenForge-equivalent or own `tizen` host), Rust `cdylib` entry, armv5te soft-float cross build, Nix/Tizen SDK, unsigned/signed artifacts, emulator run, CI job | 4–7 days |
| **T1. Window/GL/input/lifecycle** | Tizen Wayland window, EGL/GLES context, 1920×1080 8-bit surface, remote key map (Back=ESC, media keys, repeat), pause/resume/redraw, frame pacing, opaque-with-video compositing check | 7–12 days |
| **T2. Text & graphics dependencies** | Static SDL2 + SDL2_ttf build (bundled FreeType), link our `gfx`/`text` to it, verify shaders incl. straighten/glass/frost, optional `libass-plx` for RTL, texture limits | 4–8 days |
| **T3. Platform services** | App data dirs + cache/history/settings/library/logs, libcurl SONAME/CA, locale/time, icons/splash/manifest, env overrides | 3–5 days |
| **T4. Playback adapter (native Player)** | `TizenPlayerSession`, `ControlState` bridge, display/plane binding, prepare/play/pause/seek/stop, buffering/errors, audio/text tracks, pause on lifecycle, basic stats, errors, source compatibility checks | 8–15 days |
| **T5. Subtitles & audio tracks** | Cue receiver + timed text draw, Off/track selection, external SRT, embedded text (SRT/ASS best-effort), language mapping & READY/PLAYING selection retry, subtitle control UI; **exclude** PGS/VobSub/FFmpeg PCM | 5–10 days |
| **T6. Integration/polish/testing** | Full app regression on Tizen (Home/Detail/Search/Settings/Library), skip/next/history/prefs, emulator + retail TV matrix, error messages, docs, CI artifact | 5–10 days |
| **MVP total** | T0–T6 | **~6–10 weeks** |
| **Later parity** | libass/ASS styles, PGS/VobSub bitmap overlay, DTS/TrueHD/FLAC audio decode→PCM via EsPlayer/FFmpeg, container matrices, Dolby Vision testing/fallback, Tizen Store signing, older Tizen hacks | **+4–8 weeks** |

First **timeboxed spike** (Phase 0, ~3–5 days): build a hello `.tpk` with a Rust cdylib + Tizen host; open a Tizen window; draw one rectangle/text with our GLES/text path via static SDL2/ttf; receive remote keys; log lifecycle; install on emulator or a retail set. If this fails, stop before touching app code.

### Suggested phases

0. **Spike** — prove hosted Rust build, window/GLES, text linkage, remote keys, install/sign on one Tizen 6+ TV or emulator.
1. **Platform shell** — `tizen` feature in `app`/`nuvio_platform_tizen`; app data paths, cache, net, prefs/history; render Home/Movies/Series/Search/Settings; no playback yet except a test stream.
2. **Playback MVP** — `TizenPlayerSession` for native `Player`; controls overlay; skip/next integration; buffering/error states; track picker (app-drawn text subtitles only); TV validation on real Tizen 6+ and emulator.
3. **Parity** — audio/subtitle edge cases, codec policy, libass/PGS if required, performance screenshots/profiling, `cargo xtask tizen` + CI `.tpk`.
4. **Distribution** — signed release flow (user cert or Apps2Samsung), docs, known-limitations page; decide whether Tizen Store is ever worth it.

---

## 6. Risks and unknowns

| Risk | Severity | Evidence / mitigation |
|---|---|---|
| Video plane/window compositing on real TVs | High | Plyn's Smart Hub show-through fixed with opaque+`video_has`; test `SetOpaqueState`/window alpha on Tizen 6–10. Our webOS transparent-window path is not sufficient. |
| Subtitle rendering gap | High | Native Player draws none; Plyn confirms cues only. Budget T5 or limit Tizen v1 subtitles. |
| Unsupported audio (DTS/TrueHD/FLAC) | High for movie libraries | S90C native player errors; needs CPU transcode or filtering. Plyn's EsPlayer PCM path is large. |
| Dolby Vision / HDR handling | Medium–High | Samsung panel limits; TizenForge reports HDR10/HDR10+/HLG, no DV; our title classification must not promise DV playback. |
| Tizen model/version fragmentation | High | References test one or few sets; APIs/private libraries vary by Tizen version; Tizen 4/5 `.so` loading blocked by UEP; Tizen 9 launcher quirks. Recommend Tizen 6+ only. |
| Signing/distribution friction | Medium | Public dev certs insecure/expire; Samsung cert needs account/DUID list; Apps2Samsung re-signs; store is separate. |
| Text engine / static SDL build | Medium | Tizen lacks SDL; Plyn's static SDL2/ttf build is proof and a reference. Licensing/notices and build cache needed. |
| Shared code regressions from cfg | Medium | New `tizen` cfg alongside `wayland` must keep webOS CI green; `nuvio_gfx`/`controls` refactors isolated. |
| Performance/memory | Medium | TizenForge S90C GLES ~6.3 ms CPU/frame and ~30 MB RSS for simple scene; our app is heavier (art/text caches); profile on TV; 1080p UI only. |
| No test hardware locally | High | We have an LG webOS TV only; need a Samsung Tizen 6+ TV or Tizen Studio emulator + signing cert for any device-side verification. Emulator differs from retail (audio, AV1, window alpha). |
| Reference-code maturity | Medium | TizenForge is GPL-3.0-only, AI-written, partly unverified; Plyn's host is experimental/emulator-first; `nuvio-native-legacy` is C and has known Tizen 4/5/9 defects. Use as evidence, verify ourselves. |

---

## 7. Decisions to make before writing Tizen code

1. **Version floor**: Tizen 6.0+ only, or invest in Tizen 4/5 hacks? Recommended: 6.0+; keep JS WGT for older.
2. **Distribution**: dev-mode / Apps2Samsung only at first? (Recommend yes; store later if ever.)
3. **Subtitle scope for v1**: embedded/external text subtitles only (app-drawn), defer PGS/VobSub/ASS styling? Recommended yes.
4. **Audio scope**: reject/warn on DTS/TrueHD until a PCM transcode path exists, or budget the FFmpeg/EsPlayer work up front? Recommended warn + prefer compatible streams first.
5. **Playback target**: native `Player` HTTP/HLS/DASH direct playback first; only build Plyn-style Feed if Comet/TorBox sources commonly cannot be played.
6. **Code layout**: add a `tizen` feature + `platform-tizen` crate in this repo, or a separate fork/repo sharing crates? Given the platform split, a feature in `nuvio-rs` with CI jobs is practical; `plyn`/`nuvio-native-legacy` did separate platform modules.

---

## 8. Source notes and measurements

### TizenForge (`github.com/TizenForge`, read 30 Dec 2026)

- `platform` workspace: `tizenforge-app`, `-window`, `-media`, `-graphics`, `-image`, `-system`, `-gamepad`, `-speech`, `-http`, `-sys`, `-slint`, `-dali`, `-efl`, `-webview`, etc.; GPL-3.0-only. `platform/docs/scope.md`: status per C# API; many parts "Complete" only on S90C/Tizen 7.
- `platform/docs/tv-hardware.md`: S90C (2023) Mali-G51 2-core, GLES 3.2, 1920×1080 app surface, no 120 Hz app mode, 32-bit ARM, ~4 Cortex-A72 cores.
- `platform/docs/tizenforge-window.md`: window/EGL/GLES/keys; `Window::grab_keys`, repeat keys, `text_input`, `resource_id`, frame callbacks; Back = ESC; overlay requires `window.priority.set`.
- `platform/docs/tizenforge-media.md`: `Player` file/HTTP stream, video plane via `set_display(resource_id)`, prepare_async 6–21 ms return / 250–390 ms event on S90C, playback completed; `EsPlayer` packet steps; `set_subtitle_file` cue callback; `track_count/current_track/select_track`; HLS adaptive variants; no DRM binding documented.
- `platform/docs/media.md`: HDR selected from stream; AVOC reports SDR/HDR10/HLG/HDR10+; S90C cannot decode DTS/TrueHD; private FFmpeg `AudioDecoder` can decode DTS/TrueHD/FLAC/ALAC/Vorbis on CPU; AC-3/E-AC-3 output and Atmos availability depend on receiver/CEC config; no gapless next (`player_set_next_uri` absent).
- `platform/docs/presentation.md`: Wayland-TBM/ARGB/NV12 experiments; transparent ARGB windows/client composite issues; native player drives video plane 70; ARGB UI over video keeps ZeroCopy; 8-bit max UI buffers.
- `loader`: `.tpk` packaging for Tizen 4+ with `TizenForge.Loader.dll` + `tfdotnet` + Rust `cdylib`; Tizen 3 native host; Nix flake; signing docs: public dev certs (author expired July 2021, public keys), own Samsung author/distributor certs, DUID max 50, author cert reuse rule; `nativeApp` options (glibc 2.24/2.20, `tizen3`, licenses, metadata `use.network`).
- `tizenforge` CLI docs: TV developer mode + SDB, root optional for logs/screenshots/keys; tested S90C Tizen 7.0 only; Android runtime/launcher also offered.
- Caveats: AI-written code/docs; one tested TV; project explicitly "not a Samsung product".

### Plyn (`plyn-tv/plyn/docs/tizen.md`, `tizen/host`, read 30 Dec 2026)

- Tizen MVP: hosted `libplx.so` loaded by C# `PlxHost` (`tizen80`, Tizen.NET 8.0.0.15631), static SDL2 + SDL2_ttf built by `tizen/build-sdl.sh` (no HarfBuzz), Ecore_Wl2 window + EGL created by the library, `player_set_ecore_wl_display` to bind video.
- Scope: emulator x86_64 and retail armv7 package; URI driver uses native `libcapi-media-player`; Feed driver uses `EsPlayer`/FFmpeg/libass.
- Findings: retail Tizen 9/10 sets exist and were used for partial tests; first retail report UA65CU7700 showed no picture?/title refusals; fixes for multi-audio track selection by language, text subtitle cues, media key grabs; Smart Hub transparency issue fixed via opaque+`video_has`; emulator has no audio path and no AV1; packet player retail probe passed 64 checks (demux/clock/EOS/codecs) but picture/audio/Dolby Vision unverified; static SDL2/ttf and libass/FFmpeg staged; TPK ~26 MB.
- Host `PlayerNative.cs` comments: Tizen `player` library `libcapi-media-player.so.0`, `player_set_ecore_wl_display`, track APIs; player `player_subtitle_updated_cb` delivers cues; no subtitle render by TV; `player_select_track(TEXT)` in READY ignored on one Tizen 10 set until PLAYING; `player_get_track_language_code`.
- Caveats: experimental; many unverified retail paths; its `TizenUriDriver`/FFmpeg work is far beyond a UI port.

### Other prior art

- **`iqui27/nuvio-native-legacy`** (C native TV client, unofficial): README and `tizen-tpk/README.md` report Tizen 6.0 AU7000 working on a retail TV (video/audio/subtitles), Tizen 8+ separate package, Tizen 9 package can launch only through Apps2Samsung in their tests, Tizen 4/5 needs memfd/in-memory ELF loader because UEP blocks loading app `.so` files, audio focus via AudioStreamPolicy was unreliable. Not Rust, not this codebase; useful proof that Tizen native Nuvio-class apps are possible and where they break.
- **`NuvioMedia/NuvioTVSmart`** (official JS app): supports Samsung Tizen 3+ via `.wgt`; this is the fallback for older Tizen and already covers Tizen users today, reducing the urgency of a native port for old sets.

---

## 9. What would I do next (if approved)

1. Keep this document as the decision record and do **not** add Tizen dependencies or code yet.
2. If the user wants to proceed, start Phase 0 only: a throwaway/thin `tizen-spike` outside the main product path proving `.tpk` build/install, window/GLES, static SDL2_ttf text, remote keys, and one native `Player` stream on a Tizen 6+ TV or emulator. No UI rewrite and no app feature gating until the spike passes.
3. Only after the spike: turn the reusable platform pieces into a `tizen` feature + `platform-tizen` crate, then port the playback adapter and subtitles in the order above.
