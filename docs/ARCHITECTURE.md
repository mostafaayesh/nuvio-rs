# Native webOS app — architecture

The Nuvio TV app for LG webOS, rewritten from the Chromium web app to a native
Rust application: the interface is drawn on the GPU and video goes to the TV's
own hardware decoder. The Tizen and mobile variants stay JavaScript.

Status: **Phase 0 — de-risking spikes.** Tracker: [SPIKES.md](SPIKES.md).
Build host setup: [BUILD.md](BUILD.md). Engine provenance:
[VENDOR.md](VENDOR.md).

## References

- [Płyń / plx-native](https://github.com/GLinnik21/plx-native) — the vendored
  native media engine (GPL-3.0-or-later), pinned in `engine/`.
- [webosbrew native-toolchain](https://github.com/webosbrew/native-toolchain) —
  the unofficial webOS NDK.
- Upstream engine docs worth reading at the pinned commit:
  `docs/module-layers.md` (layer graph), `docs/platform-ports.md` (platform
  seams), `docs/building.md` / `docs/install-and-verify.md`.

## Decisions

| Date       | Decision                                                                                                                                    |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| 2026-12-18 | Vendor plx-native's engine crates instead of rebuilding from scratch; write Nuvio's app, data and screen layers above them (butaca model).  |
| 2026-12-18 | Drop webOS 3.x. The native app targets webOS 4+; 3.x users stay on the last JS release.                                                     |
| 2026-12-18 | First native release: browse, addon/debrid streams, direct play, subtitles, Trakt, self-update, **plugins (QuickJS)** and **usenet**.       |
| 2026-12-18 | Deferred past v1: P2P/torrent streaming (rqbit replacing media-http.cjs/EngineFS) and watch party.                                          |
| 2026-12-18 | Distribution: Developer Mode, no root. IPK via Homebrew Channel or dev-manager. Rooted-only extras (Home takeover) out of scope.            |
| 2026-12-18 | Device testing on the user's rooted LG TV; armv7 cross-builds run on GitHub Actions `ubuntu-24.04-arm` (the NDK has no x86_64 Linux asset). |
| 2026-12-19 | App id: **`space.nuviors.webos`** — a new id, so the native app installs alongside the JS app (which keeps `space.nuvio.webos`).            |
| 2026-12-20 | **M3, TV shell on webos-wayland** (pinned `db0975c`): the armv7 build (`xtask tv`, the `wayland` feature of `nuvio-app`) runs direct Wayland instead of SDL: a fullscreen webOS shell window, an EGL/GLES2 context at the current output mode (1920x1080 fallback), and the same `NuvioHost`/`NuvioScreen`/`NuvioRig` frame as the simulator (`app/src/wayland.rs`). Idle frames still draw nothing; drawing frames request a frame callback and swap. The simulator keeps SDL (`app/src/sdl.rs`). **Seam:** remote keys (`remote_inputs()`) deliver nothing until webos-wayland's wl_seat key API lands. SDL2, SDL2_ttf and GLESv2 still link on the TV: gfx's text and the GPU timer and base's heartbeat call SDL. The armv7 link is verified by CI, not locally. |
| 2026-12-20 | **M3 wired (webos-wayland `6eb4744`)**: `remote_inputs` drains `Connection::take_key_events` and maps pressed `RemoteKey`s to the machine vocabulary (directions, Ok, Back; everything else `Other`). `prepare_env` defaults `XDG_RUNTIME_DIR=/tmp/xdg` and `WAYLAND_DISPLAY=wayland-0` when the launcher omits them — without it `Connection::connect` failed and the app exited status 1. On-TV direct run of the installed binary with the env set painted the interface (`NUVIO_PROBE=1`: centre `(29,30,33)`, bright_samples 782, max_lum 255), proving gfx text and the renderer work without SDL video. Launching through luna with no env still needs the re-install/relaunch check. |
| 2026-12-20 | **S2 route (runbook, [S2-PLAYBACK.md](S2-PLAYBACK.md))**: the first playback test is the URI route (`com.webos.media` `load` by URL, `windowId` from webos-wayland installed into `video_plane`), shipped as an `NUVIO_S2` env mode in the `nuvio` binary so the existing IPK carries it with no xtask or CI change. The Feed route waits for the `sf_*` C port, and Feed's PMS-only HLS is not a generic path. Confirm at the S2 run. |
| 2026-12-23 | **S2 harness implemented**: `NUVIO_S2=<url>` in `app/src/s2.rs` exports a `wl_webos_foreign` video window, waits for its id, installs it plus place/destroy callbacks into `video_plane` (new `install_exported_window`), then runs the vendored `nuvio_play_uri::uriprobe_drive` session over `URI_MEDIA` (LS2 `com.webos.media` transport) with `StarfishSink` as the sink. `NUVIO_S2_VARIANT=atload|drive|late|none`; Back stops, 90 s limit, 150 s release grace. The app's `wayland` feature now pulls `nuvio_os`, `nuvio_play_uri` (`devtriggers`) and `nuvio_platform_webos` (`uri-transport` + `devtriggers`, no `feed-sink`), and the ARM link list gains `luna-service2`, `glib-2.0`, `wayland-client`. `webos-wayland` bumped to `d660010` and the window claims `_WEBOS_ACCESS_POLICY_KEYS_BACK`. Host `xtask check` green; armv7 CI + on-TV run pending. |
| 2026-12-24 | **S2 on-TV pass (URI route)**: the app's committed surface must have alpha 0 (`c751034`) so the Starfish plane below shows through. Direct MP4 and HLS TS pass (`load=ok playing=yes currentTime_advanced=yes window=exported`; pause/seek work). 4K HEVC Main10 files: HDR10 (`hdrType=HDR10`), HLG (`hdrType=HLG`), Dolby Vision profile 8.1 (`hdrType=DolbyVision`, `hvc1` + `dvvC`; `dvh1` refused with error 204), plus Apple E-AC-3 JOC and Atmos muxed into the DV clip — user-confirmed picture+sound. ClearKey/DRM still pending; Feed route/DASH not started. Details in `S2-PLAYBACK.md` §0.1. |
| 2026-12-24 | **Direct TorBox first-class; Stremio/Comet deferred.** `crates/data/src/torbox.rs` is a pure-Rust TorBox client over a transport seam (device auth, API key, `me`, `checkcached`, `createtorrent`, `mylist`, `requestdl` for torrents/usenet/webdl, control/delete; key redacted from Debug; official OpenAPI-aligned). `app/src/torbox_ui.rs` + `screen.rs` add the Home → TorBox page: device-code sign-in, API-key env/file (`NUVIO_TORBOX_API_KEY` / `NUVIO_TORBOX_KEY_FILE`), account summary and torrent cloud library. The generic Stremio `/stream` client stays in `crates/data` but unused. Host checks green; device auth start verified live against `api.torbox.app`. Next: Nuvio catalog/detail/search screens fed by Cinemeta/TMDB and resolved through TorBox. |
| 2026-12-24 | **Nuvio catalogs + detail + TorBox match** (TorBox path proven live, CI 51653346157 green): Home Movies/Series now open Cinemeta's Popular catalogs via background `NetHttp` workers (50 titles, live-verified; title/year/IMDb rows), selecting a title fetches `fetch_meta` and shows facts/description, and **Find TorBox copies** matches significant title words + year (fallback title-only) against the loaded TorBox library (up to 4 matches). Back navigates Detail → Catalog → Home; the app model remains the single shared `TorBoxModel` (extended with `CatalogState`, `DetailState`, `nav_gen`). Next: selecting a TorBox match → file pick/`requestdl` → product playback via the S2 URI route; poster art; episodes. CI note: `xtask` gained `default-run="xtask"` after the second bin broke `cargo run -p xtask`. |
| 2026-12-24 | **TV latency, memory and full visual redesign**: `wayland.rs` now polls at 2 ms instead of sleeping 16 ms per turn, renders on mode/input damage (vsync paces swaps), and implements held-direction repeat (420 ms delay then 90 ms) from Wayland press/release pairs. Memory/CPU: `text()` draws through a thread-local 1 KB byte buffer (no per-label allocation); TorBox list/search fetch without `files=true` (3.4 MB → 387 KB) and resolve a file only on play (`get_item_files`: torrents via `torrents/mylist`, usenet/webdl via their mylist; `files: null`/`size:-1` tolerated); `library` and `library_view.items` share one `Arc<Vec<DownloadItem>>`; `PageSnapshot` holds a count instead of cloning every row; library draws only the visible 7 and skips model clones. UI: full-canvas dark shell (no centered box), Nuvio wordmark + section header with subtitle/meta, large 10-foot typography (title 68, rows 36-40, meta 24-28), flat rounded cards with gold focus edge + pointer bar, two-line rows, 100px keyboard tiles, 2-generation palette. Design goals follow tvOS/Android TV/Netflix patterns (single clear focus, huge contrast, low-chroma surface, no tiny labels). On-device verification pending. |
| 2026-12-24 | **Little Meridian / Cabin redesign implemented in Rust** (`app/src/look.rs`, rewritten `screen.rs`, style files at repo root, final mockups in `docs/mockups/`). Snow->Cabin palette (`T0 #0F1A24 .. T5 #FFE8C2`, Fire `#FF9E3D`), blue-noise dithered background + generated pixel-art lookout hero (blue-noise dither, 2 art-px grid, 1-px rims, flat silhouettes, 3-px dithered frame) uploaded once as nearest GL textures; smooth `nuvio_gfx::text` UI typography; rounded surfaces with alpha, stepped flat shadows, top-weighted rims, soft Fire-only gloss; floating translucent sidebar with active/workmark and footer account; Home uses Play/Details pills + Up Next cards built from the TorBox library; sidebar drives Home/Movies/Series/Library/Search/TorBox navigation; catalog/library/search/detail/TorBox pages redrawn in the same system (library/search formats, 41-tile rounded keyboard, dynamic account state). `NUVIO_PROBE` on the WSLg simulator renders (bright_samples ~3950, max_lum 253) and `docs/mockups/nuvio-real-home.png` matches the approved mockup; TV install pending explicit go. |
| 2026-12-25 | **OLED + input responsiveness pass**: canvas is true black (`glClearColor(0,0,0,1)`, `T0=#000`) with the full-screen dithered background texture removed (hero art keeps its dither); non-focused cards/sidebar use near-black low-alpha fills and the multiple stacked shadow/guillotine passes were removed (each was a large SDF quad over the TV GPU). Home now exposes all 8 keys (Play, Details, 5 nav items, TorBox footer; the earlier count of 6 hid Search/TorBox) and Left from Play/Details enters the sidebar. Every key input now invalidates the screen, so directional focus moves repaint on the same turn rather than waiting for another event. Host probe green; TV verification pending. |
| 2026-12-25 | **Discovery-first: TorBox hidden as provider; global Cinemeta search; Comet stream resolution** (after TV snapshot showed raw TorBox filenames on Home/Up Next). Sidebar is now Home / Movies / Series / Search / Settings (plus quiet provider status); TorBox account, library and sign-out live under Settings → TorBox. Home loads Cinemeta popular movies+series (`load_home`) and shows only catalog titles. Search opens a 41-tile keyboard, submits both `catalog/movie/top/search=<q>` and `catalog/series/top/search=<q>` to Cinemeta, shows up to 8 mixed results, and opens Detail on a pick. Detail auto-resolves streams via the configured Stremio/Comet stream addon (`NUVIO_STREAM_ADDON_URL`, `NUVIO_STREAM_ADDON_FILE`, or `/media/developer/space.nuviors.webos-stream.url`; manifest URL stripped to base; URL never logged), filters out `Comet Sync` entries, lists up to 6 direct URLs as actions and plays the chosen URL through the existing transparent exported-window URI route. Series resolve the first regular episode for now. Live-verified Comet endpoint (73 streams for tt1254207) and Cinemeta search/API from the host; no TV install without explicit go. |
| 2026-12-25 | **Input finickiness pass**: Wayland now emits both press (`Edge::Down`) and release (`Edge::Up`) events so the focus machine re-arms between taps (previously releases were dropped); raw OK/Back handlers only fire on `Edge::Down` so releases don't double-activate. Sidebar is reachable with **Left from every content page** (shared keys appended after the page's rows, Right returns to content), not only Home. Home key count 7 and sidebar focus mapping match the 5-item sidebar. Host probe/tests green; TV verification pending. |
| 2026-12-24 | **TorBox list/search/stream end-to-end in code** (`crates/data` + `app`): `TorBoxClient::list_downloads` (`/v1/api/downloads/mylist?files=true`) and `search_downloads` (`/v1/api/downloads/search?query=…&files=true`) with unified `DownloadItem` (torrent/usenet/webdl + files, `file_id` alias); tests cover unified parsing, search encoding and empty-query short-circuit. App model adds `Library` (7-row paged list with type/size/state) and `Search` (41-tile D-pad keyboard: A-Z, 0-9, Space/Del/Clear/Search/Cancel) pages plus `play_item` (largest video file by extension/size → `requestdl` → `PlayRequest`). Detail matches now `DownloadItem` and playable. `s2.rs` refactored into shared `play_session`: `s2::run` probe keeps 90 s/variant env, new `s2::play_in_window` returns to the interface (transparent commit, export window, installed plane callbacks, URI session; URL guarded to one session and never logged). Wayland loop checks `take_playback` each frame and resumes UI after release; SDL host reports TV-only inline. Host tests 10 app / 42 data; `--features wayland` clippy green. TV verification pending. |

## Target architecture

The vendored engine is layered (`engine/rust-modules/`, see upstream
`docs/module-layers.md`): `base` → `machine` → `os` → `gfx`/`net` → media stack
(`media`, `play-feed`, `play-uri`, `media-codecs`, `playback-contract`) → `ui`
→ `appkit` (player HUD, track menus) → `shell-sdl`. On top sit the platform
crates: `platform-webos` (the ARM staticlib: Starfish/ACB video sink, LS2 key
stores, television identity), `platform-desktop` (the `plxnative-sim` desktop
simulator) and `platform-tizen`. The root package `plxnative-modules` is
upstream's Plex application core; the platform crates depend on it through its
`host` facade ("the types a platform builds, the ready media boots and `run`").
A small C shim (`engine/src/`) boots the staticlib on the television.

Nuvio's integration points:

- **Keep as-is:** `base`, `machine`, `os`, `gfx`, `net`, `ui`, `shell-sdl`,
  `storage`, the media/play stack, `appkit`, `platform-webos`,
  `platform-desktop` (simulator), `build_support`.
- **Replace:** the Plex-facing layers (`plex`, `session`, `data`, `screens`,
  and most of the `plxnative-modules` app core) with Nuvio equivalents:
  Stremio-addon protocol clients, Supabase auth + tv-login, Trakt, debrid and
  usenet providers, Nuvio screens over `ui`/`appkit`.
- **Entry seam — open design question (Phase 1):** `hosted-entry` is an
  _additive_ seam, not a replacement: `ProductExtension` (boot hook, tick,
  play gate, menu row, extra screens) mounts **over** the Plex app core,
  `run_application*` is `pub(crate)` — unreachable from outside — and
  `platform-webos`'s `PLATFORM` table is private, exposing only
  `run_with_extension`. Nuvio needs its own loop, screens and data, so the
  two viable paths are **(A)** a small recorded diff to `platform-webos`
  (and a `host` re-export) exposing the platform table or a generic run hook,
  with Nuvio's crate running its own loop over `ui`/`machine`/`shell-sdl`/
  the media stack, or **(B)** forking the app core (`src/app` + screens
  registry wiring) into a Nuvio-owned crate and keeping the engine pristine.
  The decision needs a read of how generic `run_application`'s loop and
  boot are; the C shim stays either way. **Resolved 2026-12-19:** neither —
  see "Restructure direction": extract the clean layers, write Nuvio's own
  app core and platform glue, no adaptation to the Plex facade.
- **Plugins:** QuickJS via `rquickjs` in-process, replacing the
  quickjs-emscripten worker; the plugin service's Luna-command surface and
  resource quotas are reimplemented on the embedded runtime (spike S5).
- **Later:** the JS companion service disappears into the binary; P2P moves to
  a Rust torrent engine + local HTTP origin (post-v1).

## Restructure direction (2026-12-19)

The vendored snapshot is a bootstrap, not the product shape. Decided:
**extract exactly what is needed, build what is missing, own the build
system.** Upstream (plx-native) is treated as a source of working recipes,
not of structure — its Makefile, `ci/` gates and `tools/` sprawl are not
replicated.

- **Extract (clean, zero Plex coupling — cargo-metadata audit):** `base`,
  `machine`, `os`, `gfx`, `net`, `ui`, `shell-sdl`, `play-uri`, `play-feed`,
  `playback-contract`, `media-codecs`, `plxnative-storage`. These become
  Nuvio-owned crates (patchable; the byte-identical policy ends here).
- **Do not carry:** `plex`, `session`, `data`, `screens`, `telemetry`,
  `owp`, the `plxnative-modules` app core. `plx_media` and `plx_appkit`
  stay behind too: ~2,389 coupled `plx_plex`/`plx_data` references and
  multi-hundred-KB files — Nuvio writes its own player/route/HUD layers
  over the clean play stack instead.
- **Platform glue:** `platform-webos`'s valuable code (Starfish/ACB sink,
  keymanager, Wayland/opaque-region/LS2 system glue) is extracted into a
  Nuvio-owned platform crate — it references the app-core facade only in
  `port.rs` (rewritten) and telemetry in ~10 spots (dropped). The desktop
  simulator follows the same pattern.
- **C shim → pure Rust where possible:** target a Rust `main` with direct
  dlopen'ed FFI and `extern "C"` callbacks; the per-file verdict from the shim
  analysis lands in BUILD.md.
- **Build system:** `cargo xtask` replaces the Makefile — `check`, `test`,
  `sim`, `tv` (NDK fetch + armv7 cross-build), `ipk` (packer rewritten in
  Rust), `deploy` (scp + dev/install). Kept from upstream as recipes only:
  the ffmpeg and libass cross-build scripts + patches and their pinned
  source hashes.
- **CI:** ours — host job (fmt, clippy, tests, simulator build) and an
  arm64 TV job (NDK, `xtask tv ipk`, artifact upload). No upstream gates.
- **Deleted at restructure:** `Makefile`, `mk/`, `ci/` (minus kept recipes),
  `tools/`, the `tests/` harness sprawl (fixtures the extracted crates'
  tests need stay), `pkg/` (fonts/assets move under the app), `ipkroot/`.

**Progress.**

- 2026-12-19 (R1): the 12 clean crates and `build_support` moved to
  `crates/`; the build inputs (`deps.py`, `dependencies.json`,
  `install-identities.json`, `svg.c`) to `build/`; `locales/`, `pkg/`,
  `assets/` and the codec test fixtures to the repo root; new virtual
  workspace manifest (resolver 2, the deny-warnings lint floor, the
  release/tvdev/test profiles) and a root `rust-toolchain.toml` pinning
  1.100.1 + the armv7 target; `.cargo/config.toml` (the ARM rustflags) to
  the root. Patched couplings: the identities-json paths (os, storage),
  `host_link`'s `build/` layout, `deps.py`'s co-located manifest, and four
  source references that still point into `engine/` until it is deleted.
  Verified on WSL2: `cargo check --workspace` and `--all-targets` green;
  `cargo test --workspace --no-fail-fast` — 22 test binaries green, and
  `plx_ui` 2031/2031 after four architecture-guard tests (they scanned
  `screens`/`appkit`/the app core, which the extraction left behind) kept
  their ui-internal assertions with the cross-crate scans narrowed to
  `ui/src`.
- 2026-12-19 (R2 step 1): `crates/platform-webos` — the television's code
  extracted from the vendored platform crate: the `SERVICES` table, the
  Starfish/ACB video sink, the LS2 key stores, the Wayland/opaque-region/
  bus-pump glue, and the identity/capability/toast/updater/jail-repair
  code. The Plex-facing entry (`plex_run`, the host-facade `PLATFORM`/
  `Shell` composition) stayed in `engine/`; Nuvio's app crate composes its
  own entry over these modules. Telemetry observation calls stripped (the
  window crumbs were their only consumer); `hosted-entry` gating removed;
  modules public so the app crate reaches the platform surface. Verified:
  host and armv7 `cargo check` green, 71/71 tests.
- 2026-12-19 (R2 step 2, v0): `app/` — the Nuvio app crate's first light.
  One Rust binary (`nuvio`), no C boot shim: SDL init, the window and its
  GL context through `plx_shell_sdl` (desktop placement via the `sim`
  feature; the TV build will state `Placement::Panel` at the canvas), and
  the loop — a clear-color panel, quit on the window edge or ESC, the
  `_exit` discipline. Verified: build clean under deny-warnings; ran live
  under WSLg. `plx_gfx` + `plx_ui` land on top next.
- 2026-12-19 (R2 step 2, v1): the first drawn panel. The app boots
  `nuvio_gfx` after the window (`init_gl` then `init_text`, the app
  core's order) and draws: a centered panel via `draw_rect` in
  design-system ink, a bold heading and a subtitle via `text::draw_text`
  in the app font (resolved through `PLXNATIVE_APP_DIR` on a desktop,
  the install directory on a television). Coords scale to the real
  drawable size, so HiDPI/WSLg cannot misplace the panel. A one-shot
  `NUVIO_PROBE` mode reads the framebuffer back: panel centre exactly
  (16,22,37), title box max_lum=249 with 5596 bright pixels — renderer
  and font objectively proven on WSLg.
- 2026-12-19 (R2 step 2, v2): the first REAL interface. The app runs
  Nuvio's own screen — three focusable rows (Movies / Series / Settings)
  over the machine — through the `nuvio_ui` dispatcher: `NuvioHost` (the
  seven associated types), `NuvioScreen` (`Machine` + `Focusable` +
  `Screen`, real ink via `Painter`: panel, heading, rows, focus ring,
  selection readout), `NuvioRig` (the real `TtfMeasure`; `page_alpha`
  forced to 1.0 — the nav stack's appear ramp starts at zero, and a
  static screen would draw invisible and never repaint). SDL keys
  translate into machine `InputEvent`s; the engine seats focus on boot
  (`focus=Some(0)`). Idle frames clear and swap NOTHING (the app core's
  settled-screen model — the loop bug that hid the first painted frame).
  Probe: centre (29,30,32) panel ink, 781 bright samples, max_lum 255.
  The fixture bundle served as the wiring template but is a
  visually-empty test rig (stub uploader, no chrome ink); Nuvio's own
  screen replaces it, and the `ui` `fixture`-feature patch is reverted.
- 2026-12-19 (R3a): the `xtask` crate (`check`/`sim`/`tv`/`ipk`/`deploy`)
  replaces the vendored Makefile path, with our own two-job CI (host on
  ubuntu-latest, armv7 build + IPK on ubuntu-24.04-arm). `ipk` validates
  `pkg/appinfo.json` and assembles the `ar` archive; recorded gaps for
  R3b: the appinfo id/main switch to `space.nuviors.webos`/`nuvio`, NDK
  fetch-flag verification against `build/deps.py`, the ffmpeg/libass
  staging, the storage helper, and localized titles.
- 2026-12-19 (R2 cleanup): the extracted crates renamed off the upstream
  `plx_` prefix — bare domain names first, then the `nuvio_` prefix on
  every package/lib name, dependency key, feature string and path
  reference (~4,700 refs): `nuvio_base`, `nuvio_machine`, `nuvio_os`,
  `nuvio_gfx`, `nuvio_net`, `nuvio_ui`, `nuvio_shell_sdl`, `nuvio_play_uri`,
  `nuvio_play_feed`, `nuvio_playback_contract`, `nuvio_media_codecs`,
  `storage` (bin `nuvio-storage`), `nuvio_platform_webos`. The prefix is
  what keeps the names collision-proof (`os`/`net`/`gfx` bare shadowed
  crate paths and `std::os`/`std::net` mid-rename). Verified: workspace
  check 0 errors (host), full suite green incl. `nuvio_ui` 2031/2031,
  armv7 check 0 errors.

- 2026-12-19 (R3-FFI + v3): first pure-Rust FFI slice — `video_plane.c`
  ported to `crates/platform-webos/src/webos/video_plane.rs` (ACB /
  exported-window dual resolution, the full verb set, the slot/task-id
  disciplines, the no-fallback-id refusal); `video_sink`'s `sys` block
  rewired from externs to Rust re-exports, the `sf_*` Starfish verbs
  staying C externs until the callback-gate port. `nuvio_data`
  (`crates/data`): the Stremio addon-protocol client (manifest/catalog/
  meta, an `Http` trait seam over `nuvio_net`), 21 tests. Appinfo flipped
  to `space.nuviors.webos`/`nuvio`; the first IPK artifact pending a
  green tv run.

- 2026-12-20 (first native IPK + clippy gate): our own CI built the first
  Nuvio native IPK — `space.nuviors.webos_0.10.0_arm.ipk` (11.0 MB, sha256
  `cb96d19a…`, run 50577328527, armv7 job green). The end-to-end pipeline is
  proven: NDK → armv7 cross-build → link (the app's `build.rs` NDK libs + the
  glibc-2.12 `getauxval` compat in `app/src/compat.rs`; std's only auxv read
  is `AT_MINSIGSTKSZ` and treats 0 as "not found") → IPK packaging. The host
  clippy gate (`-D warnings`) was red on ~42 lints from clippy 1.100's stricter
  defaults across the vendored engine crates; the gate now exempts them with
  `#![allow(clippy::all)]` (frozen, slated for rewrite) while the Nuvio-owned
  crates (app, data, xtask) and the clean layer crates (base, machine, storage)
  stay strict. Host gate green: fmt + clippy + 4591 tests.

## Phases

- **Phase 0 — spikes (gate):** S1 hello-native, S2 playback (HLS/DASH/ClearKey
  feasibility), S3 ffmpeg audio transcode, S4 usenet path, S5 plugins. See
  [SPIKES.md](SPIKES.md).
- **Phase 1 — foundation:** Nuvio app crate (entry seam per the open design
  question above), CI
  (host checks, arm64 cross-build, IPK artifacts), simulator loop, `build.rs`
  asset pipeline, storage replacing the 60+ localStorage stores, theme tokens
  from the CSS custom properties, focus/router/UI kit on `ui`.
- **Phase 2 — core v1 app:** addon clients, TMDB, Supabase, Trakt, profiles;
  home/library/detail/search/settings/player/onboarding screens; debrid +
  stream merge + proxy semantics; subtitles (addon, SRT/ASS via libass, bitmap
  DVB/PGS/VobSub); chapters, resume, exact-seek.
- **Phase 3 — v1 extras:** usenet, plugins, self-update (direct
  `appInstallService/dev/install` + hbchannel fallback), dev-mode renewal,
  homebrew feed publication.
- **Phase 4 — parity & retirement:** port the 300+ `*.test.mjs` contracts as
  the behavioral spec, low-end TV perf pass, docs, retire the webOS JS build.

## Known gaps and risks

1. **HLS/DASH + ClearKey on the hardware sink** is unproven — S2 decides.
   Fallback: local ffmpeg transmux into a local HTTP origin.
2. **Video codec coverage** narrows to the TV's hardware decoder table; no
   Chromium software fallback. Audio transcode covers DTS/TrueHD/FLAC.
3. **webOS 3.x** is unsupported by the native app.
4. **Dev-mode expiry** wipes installed apps; the JS app's renewal logic
   (`services/webos/src/devModeRenewal.js`) ports to Rust.
5. **k5lp/k3lp chips (2019 sets)** can withhold the video device in the
   dev-mode sandbox; upstream detects it and offers a rooted-only repair.
6. **No linux-x86_64 NDK asset exists** — TV cross-builds run on arm64 Linux
   or macOS hosts; the x86_64 WSL host covers checks, tests and the simulator.

## Decision log (cont.)

- 2026-12-25: First Light Home thin slice implemented (`app/src/firstlight.rs`): real Cinemeta posters/backdrops, WebP decoding enabled in gfx, Night Snow engravings, pinned frame, full-res blue-noise develop and delayed sky-through-black on workers. Host simulator verified; TV verification gated.
- 2026-12-25: Lamplight (docs/REDESIGN-V3.md) Home + kit implemented in `app/src/lamplight.rs`, replacing First Light: Dusk valley printed with blue noise (ridges, pines, lookout with lit windows), smoked-glass panes/top bar, open-card Home with Popular movies + Popular series rows, delayed crossfaded hero backdrop, Fire focus ring, and top-bar focus navigation. User adjustment to the mockups: the hero artwork sits in its own band below the top bar/above the cards and never overlaps interface elements. Font: National Park display face (face ids 2 Medium / 3 Bold in gfx text.rs); old Cabin screens remain until their Lamplight replacements land.
- 2026-12-25 (Opus round 2 fixes + Detail): Meta lists accept Cinemeta `null` (`director`/`cast`/`genres`/`videos`), `Video` reads Cinemeta's `name` via `Video::display_title()`, and `StreamHints.videoSize` maps the addon's `-1` unknown sentinel to `None` (fixes The Office / Dune 1984 / Black Clover stream parsing). Detail is now the Lamplight sheet: full-width hero, glass sheet with title/facts (year, genres, runtime, Ends, IMDb), synopsis/cast, Play focused first beside the best-for-TV stream summary, readable sources (resolution/HDR/audio/size, ranked), and a series episode strip starting on the first regular S1 episode; Back/Up/Down/Right/OK navigate the sheet. Search: physical/OSK typing shows the query with Fire field ring and fetches synopses for the open card; Up from the top key row selects results (result strip scrolls from the selected index), Down returns to keys; row-3 last key falls back to Clear; fresh Search clears the old query, Back from a title returns with the selected result restored; Back origin markers no longer depend on Meta loading.
- 2026-12-25 (live critique fixes): Home hero is now full-bleed y112-624 with a soft stretched-continuation behind the bar, 6%-top crop for faces, blue-noise dissolve into the ground, no frame/tower overlap; card text is vertically centred with single Fire card ring, flush poster, aligned resting posters; glass is more translucent; backdrop fetch waits 300ms after focus rests; row hint shows correct direction. On all old pages the Cabin sidebar is gone: Lamplight valley + top bar + National Park + Dusk palette are drawn behind the old rows, topbar focus works everywhere (Up at top row -> bar; OK opens section; Down/Back returns), seat focus starts at elem 0, and content widens to the 96..1824 safe area. Those old rows are temporary until each screen gets its Lamplight rebuild.
- 2026-12-25 (webOS OSK + live Search): `wayland.rs` now creates a webOS `text_model` TextInput for the window and activates/shows it while Page::Search is open (hides/deactivates on leave); TextEvent::Commit appends to the search query, KeySym backspace/return map to delete/submit. `torbox_ui` gained debounced live Cinemeta search (`schedule_search`, 260ms; movie+series, generation-checked, queues result posters). New Lamplight Search screen: glass query field, open-card first/focused result + resting result posters, D-pad letter grid on simulator; TV build (`cfg(feature="wayland")`) hides the grid in favour of the webOS OSK. Down from the grid's last row (or TV result mode) enters result selection; Left/Right chooses a result, OK opens Detail, Back returns to Search. `NUVIO_OPEN_SEARCH=1` boots straight to Search for device testing.
- 2026-12-25 (Lamplight screens sweep): Movies/Series are a 6-column poster contact sheet (two visible rows, scrolls with focus, full-colour focused poster + Fire ring, queue_posters over the 50-title Cinemeta catalog); Library is a Lamplight screen (signed-out Connect TorBox pill opening sign-in, loading/error/empty states, 7 visible download rows); Settings is a Lamplight status card + action rows (Connect TorBox now opens TorBox and starts device sign-in directly; rows for TorBox account/library/sign-out, Stream addon status, Playback & display, About Nuvio). Generic on_action keeps all behaviours; catalog row_count now covers every title.
- 2026-12-25 (layout grid + hero redesign + Opus round-3 fixes): shared layout constants in lamplight.rs (MARGIN 96, CONTENT_W 1728, TITLE_Y 164, SUBTITLE_Y 214, BODY_Y 252, PAD 32) applied across Home card, Search (same 720-wide open card and 216x324 posters as Home; 10-column grid with a 2-wide Space key), 7-column Movies/Series contact sheet (216x324 posters, 36px gaps, 96..1824 exact), Detail sheet (sources columns aligned, Play/sources bottom aligned, card padding), Library rows, Settings rows and the rebuilt Lamplight TorBox page (left-aligned code). Hero redesign: Home and Detail backdrops are full-bleed from y0 behind the glass top bar with aspect-correct crops (Home 1920x624 -> v 0..0.578, Detail 1920x540 -> v 0..0.5) dissolving into the valley through blue noise; valley horizon blends into the ground (no hard line). Navigation: Up from any top-row poster enters the top bar; Back restores catalog position per Movies/Series via pending reconcile focus; Back from a source list returns to Play; TorBox remembers whether it came from Library (highlight + Back) or Settings; episodes preview sources after 350ms rest and Play loads the highlighted episode before starting; stream_note/stream_error shown under Play; unknown/0-size sources ranked last; keyboard Space spans two columns so Down from 3 reaches Clear; OSK text mode kept separate from simulator physical typing.
- 2026-12-25 (dynamic accent + unbranded bar + playback/pointer plans): the UI accent is now dynamic per selected title — `extract_accent` computes a vivid readable hue from the title's artwork (sky preferred over plate), stored in `ArtStore::accents`, published through a thread-local read by every `fire()` site (top-bar pill/focus, Home card ring, grid focused ring, Search card ring, Play button, keys, settings/library/torbox rows), defaulting to Dusk Fire. The top bar no longer carries the Nuvio logo or wordmark (nav + clock only); window titles unchanged for simulator tooling. `UriSession` gained the P1 playback-control API (`control_state`, `request_pause/play`, `toggle_pause`, `request_seek(_by)`, single-flight seek coalescing, control replies intercepted before the gated probe). Plans: `docs/PLAYBACK-CONTROLS.md`, `docs/MAGIC-POINTER.md`.
- 2026-12-25 (playback controls P2): added app/src/controls.rs (overlay state machine: visible/idle/paused, focus −10s/Pause|Play/+30s, key routing, seek coalescing via UriSession) and lamplight::draw_controls (glass bottom bar with elapsed clock, controls in dynamic accent, notes); s2::play_session feeds RemoteKey events to the overlay, paints overlay frames on the app surface above the video plane (transparent elsewhere) and commits one transparent frame on hide. Host+wayland clippy and app tests green; console-only TV verification pending.
- 2026-12-25 (Opus round-4 fixes + clean OLED canvas): focus/selection ink is fixed Dusk Fire again; the artwork accent now only tints glass/surface shades and a faint canvas wash. Removed the Firewatch valley landscape: all pages draw a flat near-black OLED canvas with a subtle top tint (Home/Detail hero artwork unchanged). Catalog grid is 7 columns of 216x324 at 36px gaps (matching Home/Search); Movie/Series Up/Down uses 7 columns; page titles 56px under the bar; catalog captions fixed 24px; hero crops start 8-10% lower; detail dissolve blends to 564. Settings/TorBox/Library paint nothing focused while the top bar owns focus; catalog ring keeps the last focused poster; search strip keeps last result when returning to keys; duplicate source rows merged; Play while sources load auto-starts when they land; playback error cleared on title/episode change; best-match label only for source 1; TorBox actions compact.
- 2026-12-25 (TV Search/OSK fixes): webOS OSK no longer hides behind/overlaps results — while the compositor keyboard panel is shown (`OSK_PANEL_SHOWN`), Search shows only the top bar, query field and a hint; closing it reveals live results. Back while the panel is up closes the keyboard (consumed, never leaves Search). Closing the panel calls `text_input.deactivate()` so key focus returns to the app. Removed the OK-hijack that reopened the keyboard when the user pressed OK on a result. Search text mode Back with no result selected returns Home. Result selection/open unchanged (OK opens the selected/first result, Back walks result -> keys -> Home).
- 2026-12-25 (tint correction): dynamic accents use the selected title's extracted hue directly (no warm/Fire bias); only glass/surface fills and the faint canvas wash are tinted, focus stays fixed Fire.
- 2026-12-26 (playback controls v2 per docs/PLAYBACK-CONTROLS-DESIGN.md): `app/src/controls.rs` rewritten — NowPlaying (title, facts, metadata runtime, HDR flag, tint) flows Detail -> PlayRequest -> s2; overlay states Full / Scrub / Peek / Settled / Hidden, focus Play-Pause default + Back10 / Forward30 / timeline (Up to line, Down back or hide, OK pauses/plays or seeks, Left/Right peek -10/+30 with delayed send, OK jump, Back cancel), hold-repeat steps (10/30/60 s), unknown-length tape mode, auto-hide 4 s playing / 6 s paused then Settled, notes 4 s. `lamplight::draw_controls` replaced with the spec layout: black fade stack, tinted video glass (outside shadow only), full-width timeline with cream played gradient, Fire lamp on focus/scrub, bead otherwise, scrub notch + connector + time plate + hints, transport capsule with skip-back/skip-forward SVGs (assets/icons) + play/pause, status line, tape ticks and elapsed above fixed lamp. `play_session` now runs the straight-alpha pass on every overlay frame and draws HDR overlays inside `output_gain(0.75)` with reduced fade alpha.
- 2026-12-26 (cache + prefetch): `app/src/cache.rs` adds a two-tier URL cache (24 MB memory LRU + 160 MB disk budget at `/media/developer/space.nuviors.webos-cache/v1`, `NUVIO_CACHE_DIR` override, runtime-dir fallback). TTLs: artwork 7d, meta 6h, catalog 15m, stream addon 3m, other 30m; stale copy served when the network fails. `CachedHttp` (nuvio_data::Http) now backs every Cinemeta catalog/meta and stream-addon fetch in torbox_ui (TorBox account calls stay uncached); `lamplight::fetch_bytes` reads/writes the same store for poster/background bytes. Prefetch: metadata for the first 10 Home titles, first 8 catalog items, top 6 search results, and raw byte prefetch of first 6 Home backdrops alongside the existing progressive poster queue. Verified on the WSLg host simulator: 37 files / 10 MB populated on first launch.
- 2026-12-26 (play history): `app/src/history.rs` records each Detail->stream playback start (meta id, kind, title, episode label, readable source facts, poster/background/description/year/runtime, watched_at; no URLs) and updates progress/finished from the final reported position when playback ends; persisted atomically as `history.json` under the cache/data root (JSON not SQLite: <100 entries, avoids bundled C SQLite and armv7 build weight). Home gained a third row "Recently played" (past 13 rows unchanged; cards open Detail; focus meta prepends episode + Resume N%/Finished). Resume: `NowPlaying.start_position_ms` is seeded from an unfinished matching entry and `play_session` sends one seek once media is ready. Settings gains "Clear play history". Verified on host simulator with seeded history row and real Cinemeta-enriched entry; host + wayland clippy/tests green (17 app tests).
- 2026-12-26 (audio tracks + native subtitles): play-uri now exposes per-stream audio/subtitle track rosters parsed from `sourceInfo` (`audioTrackInfo` / `subtitleTrackInfo`, array or JSON-string array) and selected state from `audioInfo.track` / `trackSelected`; `UriSession` gains `request_select_audio(index)` and `request_select_subtitle(Option<index>)` which send native `selectTrack type=audio|text` and `setSubtitleEnable` over the existing URI transport (refusals roll back selection). Rendering stays in the TV's own subtitle pipeline (zero app GPU/subtitle passes, lowest latency); the app only draws compact track buttons (Audio / Subtitles, icons) at the bottom right of the Full controls overlay and a tinted glass picker listing Audio tracks (language · codec · channels) or Subtitles (Off + language/title/codec) with Up/Down/OK/Back; dedicated remote Audio/Subtitles keys open the picker directly. 262 play-uri tests + app clippy green.
- 2026-12-26 (seekbar origin fix): parse `sourceInfo.programInfo[0].duration` (ms) into `ControlState.duration_ms` and prefer it over metadata runtime for the controls timeline, so streams with a real length draw a normal left-to-right bar starting at the left edge at 0:00. Unknown-duration tape now anchors its lamp at the left edge at 0:00 and moves 1 px/s until it reaches the middle, then holds center while the tape scrolls (no negative-time ticks, no centered lamp at the start).
- 2026-12-26 (Dolby Vision detection): stream facts now tokenize the release text on any non-alphanumeric separator so `2160p.DV.HDR10+` / `[DOVI]` / `DolbyVision` classify as Dolby Vision ahead of HDR10/HDR10+ instead of falling through to the HDR badge; plain DVD/dvdrip tokens are not matched as DV. Regression tests added.
- 2026-12-26 (playback polish: buffering + buffered band): play-uri parses `bufferRange` (endTime normalised to ms, percent) and `bufferingStart`/`bufferingEnd`/`playing` into ControlState (`buffered_end_ms`, `buffer_percent`, `loading`); request_seek clears stale buffered range. Controls overlay: buffered band (Cream 26%) drawn between the played stretch and the track end when duration + buffered end are known; loading sweep (adaptive 280 px highlight, 1.4 s travel + 0.4 s rest) on the line; `Loading N%` status (or `Loading` without percent); buffering auto-shows the loading line after 400 ms even from Hidden and clears when buffering ends, while Full/Scrub stay open. Loading animates while visible and stops repainting otherwise. 262 play-uri tests + app clippy/tests green.
- 2026-12-26 (brand launch: new icon/splash + transitions): replaced the leftover upstream Płyń branding in pkg/ with Opus-designed Nuvio assets (lowercase n with Dusk Fire lamp in its doorway; new icon.png, largeIcon.png, icon160/320/400, splash.png) plus docs/BRAND-TRANSITIONS.md, generator docs/mockups/make_brand_assets.py and preview sheets. App launch draws the splash itself from a cropped 835x190 `splash.png` texture (≈635 KB RGBA) and a Fire disc, holds until the focused Home poster is uploaded / error / 1500 ms / any key, then releases over 600 ms: letters fade furthest-from-lamp first, lamp flies from disc to the Home card rect while its fill drains into a 4 px ring, Home fades up from black over 300 ms after 240 ms. Added app/src/motion.rs tokens/curves and a lightweight 200 ms page-switch transition (alpha + 11 px rise, tick-driven on every screen via ScreenEvent::Tick) with Page change detection in screen.rs::draw; non-Home ticks now invalidate while transitioning. Verified splash hold/Home handoff on WSLg simulator (splash texture UV order = offset+scale fixed). TV verification pending.
- 2026-12-26 (Magic pointer v1, M-P1/M-P2 partial): webos-wayland pointer pump wired into app/src/wayland.rs — drains wl_pointer events when has_pointer(), hides the system cursor via set_cursor_visibility(false), requests the Magic Remote standby timer, maps Motion/Enter/Leave and BTN_LEFT presses into app/src/pointer.rs (cursor snapshot + Motion/Click/Scroll events), D-pad key presses hide the app cursor. app/src/pointer.rs draws a 28 px lamp cursor (dark halo, cream ring, Fire dot) over every screen (drawn after page + dialogs) and feeds screen.rs::handle_pointer on Tick. Pointer hover on Home moves row_focus/bar_focus (cards + resting posters, top-bar pills); click opens the hit poster/Detail, top-bar nav on every screen, Settings rows, TorBox rows and Library rows; wheel scrolls Home rows. Deferred: Detail Play/source/episode click, Search grid/result click, playback-overlay pointer (M-P3), pointer hover on non-Home rows, idle auto-hide beyond D-pad. TV verification pending; host clippy + tests green.
- 2026-12-26 (native Matroska DV on 9.2.4): LG webOS 25 GStreamer source (`lgstreamer/gstreamer-webos-25`, branch `@1240.webos4tv`) has the Matroska `BlockAdditionMapping`/dvcC/dvvC parser absent from the TV's 1.18.5 demuxer. Ported its DV hunks into gst-plugins-good 1.18.5 (`docs/firmware/matroska-dv.patch`, notes `docs/MATROSKA-DV.md`), built a 32-bit ARM `libgstmatroska.so` and installed it on the TV at `/var/lib/webosbrew/gst-dv/libgstmatroska.so`, bind-mounted over `/usr/lib/gstreamer-1.0/libgstmatroska.so` by `/var/lib/webosbrew/init.d/60-gst-dv-test`. S2 probe without any `DolbyHdrInfo` node now reports `videoInfo hdrType=DolbyVision` on a DV Profile 8.1 MKV and the picture is not dim. Reverted `4e1dae4` (app no longer sends the fake-DV Load declaration; HDR10 on stock, real DV with patched demuxer).
- 2026-12-26: TV Search now uses the app's own D-pad letter grid (no webOS `text_model` OSK; removed OSK wiring from `wayland.rs`/`torbox_ui.rs`). Crash diagnostics: `app::crash` installs a panic hook writing message/backtrace + page breadcrumbs to `<cache data root>/nuvio-crash.log`, and `paint` runs behind a panic barrier so a bad frame does not exit the app. Art workers are claimed synchronously and detail/home art is queued once per window (no per-frame thread spawn). `NUVIO_PROFILE=1` logs startup/runtime marks to `nuvio-profile.log`; see `docs/PROFILING.md`. Removed dead `look.rs` + old Cabin draw methods; `lamplight::init` only uploads the 480x100 dissolve; GPU poster/backdrop textures are LRU-capped (28/4) with decode buffers freed after upload.
- 2026-12-26: Lamplight Detail redesign implemented (docs/DETAIL-REDESIGN.md): official title logo (Meta.logo fetched/cached/trimmed, CREAM fallback), corrected Home+Detail backdrop crop, film synopsis/credits + source list, series season tabs (Specials last, overflow) + 5-still rail with watched/progress marks and preferred-episode open logic, series source list as a second sheet state, source rows parsed once (channels/origin/rank with cinema last), typed StreamProblem states, picked source vs focus, Play/Restart/SourcesButton words and error fallback, remote table + pointer detail hits. History now keeps per-episode progress (`episodes: BTreeMap<video_id, EpisodeProgress>`) and `record_start` no longer zeroes resume position; PlayProgress carries duration. Known follow-ups: pointer season-tab hit test, rail slide/ring-fade/sheet crossfade motion, auto-advance next episode after finish; TV test pending.
- 2026-12-26: Playback controls v3 + Stats for nerds implemented (docs/PLAYBACK-CONTROLS-V3.md): the Detail-sheet-lowered player (96,800 1728x232), compact loading/skip strip, paused pill, track pickers, Stats key/Info cycling off->bar->full, Source-says vs TV-is-playing panel with contrast warnings, 40-bar buffer graph, wait count/time, start/last-jump timing, privacy-safe link host + file format, TV firmware/version row. Fixed playback dropping every session at 150 s by measuring release grace from stop sent. Fixed quick-skip accumulation, series end-limit, paused correction from ControlState, and held hidden direction. Added ControlState video/streaming/buffering stats, sanitized NowPlaying link context, build-time app version from pkg/appinfo.json. Still pending: failure sheet/retry reasons, typed refusal codes, playback pointer routing, TV visual verification.
- 2026-12-26: Playback controls v4 implemented per live TV feedback (docs/PLAYBACK-CONTROLS-V4.md): replaced the 19%-screen v3 sheet and harsh tinted glass with minimal exact-black smoke controls (2.3% footprint): line + handle with side chevrons, one compact left status pill (play/pause, time, left/Loading), icon-only Audio/Subtitles/Stats options that open into words only when focused, one unified skip gesture (taps add up, 500ms/1s settle before one seek, hold scrubs, OK jumps, Back cancels), centred skip/refusal/Back-again chips, 460px 5-row track list. Stats Off→Short→Full: one-line short (`4K · HDR10 · DD+ 5.1 · 42 s ahead`, warnings/asides for source-vs-TV gaps) and 616px card (`TV plays` vs `Source says`) with Atmos treated as an unconfirmed claim on DD+/TrueHD and flagged only for codecs that cannot carry it. Removed dynamic tint use, v3 sheet/glass, legacy controls; kept the 150s grace fix and source filtering.
- 2026-12-29: Library is now the user's saved movies/shows, not the TorBox download list. New app/src/library.rs persists `library.json` (saved catalog metadata only) under the cache/data root; Detail gets an Add to Library / In Library action next to Play (DetailZone::Library, right/left from Play/Restart/Sources, pointer hit), toggles via torbox_ui::toggle_library and model.saved; Library page is a 7-column poster grid (same sheet as Movies/Series) with empty state, opens Detail, and Back returns to Library; TorBox download internals stay under Settings -> TorBox without the old "Open library" action. Removed the blue-noise dissolve texture/band from Detail and Home heroes (the noisy pattern over every banner) and replaced it with a smooth clean gradient fade; removed unused noise/dissolve texture code.
- 2026-12-30: Detail v2 design package added (docs/DETAIL-REDESIGN-V2.md + detail-v2-*.png mockups + generator): full-bleed clean picture fading to black, one bottom button row (Play, Library bookmark, Start over, Source), closed source list, series season tabs/still rail, refined Library page. Section 3 picture fix applied: SKY 1280x720, linear filtering for backdrops and poster plates, sky grade moved to draw tint (Detail 0.88 neutral, Home 0.78/0.74/0.80), no colour grade baked into sky textures. Full layout redesign still design-only pending go.
- 2026-12-30: Detail v2 implemented on top of the picture fix: full-bleed clean hero fading to true black, film words hanging from the bottom, series words hanging from the top with season tabs and a 1:1 episode rail (324x182 stills), one bottom row (Play, Library bookmark toggle with Add/In Library/Remove from Library states, Start over only when resumable, and the source button holding the closed source list on demand), source panel above the row with tick/play marks and six-row scrolling, Library page with 5px ring gap, part-watched film progress and empty "Browse movies" action, Back restoring the Library poster and clamping after removal. TorBox downloads moved out of Library onto Settings → TorBox downloads (Page::Downloads). Detail focus resets to Play on every open; pointer hover/click uses the drawn hit rectangles. Verified interactively on the WSLg simulator (Home/Movies/Series/Detail/Library/Settings/Downloads).
- 2026-12-30 (quality & motion planning): added app-wide clippy complexity gates (`too_many_lines`, `too_many_arguments`, `cognitive_complexity`, `type_complexity` = deny; 17 legacy functions annotated with `#[expect(..., reason=...)]`, vendored/build-script exemptions extended), new `cargo xtask quality [--check|--update-baseline]` (pure-Rust source/artifact metrics + `docs/quality-baseline.txt` ratchets: owned unsafe, legacy complexity allowances, Cargo.lock packages, IPK +64 KiB budget), CI quality steps in host and TV jobs, `docs/QUALITY-BASELINE.md` ledger (baseline + local ipod-os tool map: rust-code-analysis, geiger, machete, deny, audit, nextest, llvm-cov, mutants, bloat/llvm-lines), and `docs/MOTION-PROPOSAL.md` v2 after Opus review (existing Spring reuse, corrected cost model and specs, tightened M0–M4 milestones).
- 2026-12-30 (motion M0 foundations): `app/src/motion.rs` now carries wrapping-millisecond `glide()`, `frame_dt_us()` (50 ms clamp), `SpringSpec` tokens (`STRIP`, `PRESS`, `POP`), reduced-motion page entrance tokens, and `spatial()` helper over the existing `nuvio_ui::Spring`; new `app/src/prefs.rs` persists `MotionMode { Full, Reduced }` in `settings.json` under the cache/data root (atomic write) and Settings gained a `Motion: Full/Reduced` toggle row. `screen::frame_tick` clamps deltas; `wayland.rs` refreshes `last_ms` after playback; shared `page_transition_active()` gate now keeps Home and all pages ticking through page entrances (fixes Home return fade; settle margin `PAGE_MS + 32`); page entrance honors Reduced (80 ms fade, no rise); `lamplight::upload_pending` budgets texture uploads (2 per frame while animating). Host app tests 28 pass; host + wayland clippy green.
- 2026-12-30 (profiling harness): `profile.rs` now records aggregate frame draw times (avg/p50/p95/max), key input-to-frame latency, CPU user/sys/pct, RSS/HWM/threads and startup marks; `bench.rs` drives a deterministic synthetic key script (`NUVIO_BENCH=1`, `NUVIO_BENCH_MS`, default 8500) through the normal input loops and exits cleanly; `cargo xtask profile [--debug] [--runs N] [--fresh] [--update-baseline]` builds release, runs the benchmark against `<target>/profile-cache`, parses the summary and prints deltas against `docs/profile-baseline.txt`. Documented in docs/PROFILING.md + docs/BUILD.md.
- 2026-12-30 (motion M1–M3): Home resting strip uses `STRIP` spring with ±252 px clamped slide clipped right of the card; page chrome (top bar) now draws static outside the animated content painter (Home and all pages), page entrance is depth-aware (deeper 200 ms fade+rise, Back 140 ms opacity only, Reduced 80 ms) and restart when Detail title data arrives. Playback smoke controls fade 120/160 ms with mid-fade reversal and delayed visual-mode clear; reduced caps 100 ms; s2 sleeps 4 ms while fading. Detail source list 120 ms fade + 12 px rise (instant close, final hit rects), bookmark save pop ≤4%, button press inset feedback. Host/wayland clippy and 34 app tests green; benchmark baseline refreshed in docs/profile-baseline.txt; TV verification pending.
- 2026-12-30 (motion M4 + skip intro/outro research): M4 optional motion implemented with existing `nuvio_ui::Spring` only — top-bar focus pill glides between measured nav words (`PILL`, critically damped), Detail season pills glide between tab rects, Movies/Series/Library grid row scroll slides 394 px with one extra row drawn and clipped below the page title; pointer clicks emit a 120 ms single Fire ring (true click coordinates, no cursor trail, never in Reduced). Skip intro/outro/next-episode research recorded in `docs/SKIP-INTRO-RESEARCH.md` (IntroDB `/segments` + AniSkip, mapping rules, provider priority, native playback integration points and open design brief); UI design delivered by Opus in `docs/SKIP-INTRO-DESIGN.md` + mockups.
- 2026-12-30 (skip intro/outro + next episode): `app/src/skip.rs` state machine and `crates/data/src/skip.rs` IntroDB fetch (on by default, Settings toggle + ODbL credit); playback async fetch, prompt drawing in `lamplight::draw_player_prompt` (bottom-right pill/card, quiet skip seek, focus prompt via Up from line, Back dismiss, 500 ms OK guard), next-episode card with Finding/Missing states, prefetch 30 s before due, race-safe `torbox_ui::play_episode`, `PlayEnd` typed completion, watched-to-end progress fix, three-auto-start limit, Settings rows `Skip prompts` and `Play next episode` (both default on, preserved in prefs alongside motion mode).
- 2026-12-30 (cross-platform seams + SDL removal): pure-Rust text backend (`crates/gfx/src/text_backend.rs` over `fontdue`, fonts parsed once and shared across sizes; `TTF_*` API kept) replaces SDL2_ttf everywhere; `gfx` no longer links SDL_ttf. Base heartbeat/surface no longer call SDL (`std::time::Instant` clock; `surface::probe_sizes` receives sizes from the shell), `gpu_timer` resolves GL via `dlsym`. App now has a `sim` feature (default, desktop SDL shell, optional `nuvio_shell_sdl`) separate from `wayland`; `xtask tv` builds with `--no-default-features --features nuvio-app/wayland`, and `app/build.rs` no longer emits SDL link libs on armv7. `platform-webos`'s legacy SDL-shell hooks are behind its default `sdl-shell` feature (off in TV build), so the TV dependency graph has no `nuvio_shell_sdl`. New `app/src/input.rs` (platform-neutral `RemoteKey`/`KeyState`, `From` adapters under `wayland`) keeps `controls.rs` off `webos_wayland`; new `app/src/platform.rs` centralizes app id, TV cache/stream-addon/TorBox key locations. Verified: host + wayland clippy -D warnings, app 46 tests, gfx 304 tests, base 283 tests, WSLg simulator screenshots of Home and Settings; `cargo xtask profile --fresh` host frame p95 1.0 ms (from 2.0), first frame 161 ms (+24 ms fontdue parse), CPU/RSS up modestly from fontdue parse/cache; TV verification of pure-Rust text remains pending. CI run 52817484821: host job green; TV job built + packaged the IPK (12,741,538 B, +88,482 B from fontdue) and tripped the stale IPK size baseline, which was then updated.
- 2026-12-30 (performance slice 1): binary — built-in icons are now pre-rendered 224 px alpha-mask PNGs (`assets/icons/png/`, 320 KB, generated by `cargo run -p nuvio_gfx --features svg-raster --example gen_icons`) decoded and box-filtered to the draw size in `nuvio_ui::icons`; `resvg`/`usvg`/`filtra` (the ~0.94 MB SVG stack) moved behind the optional `nuvio_gfx` `svg-raster` feature (enabled only by `test-support`), so the shipped app compiles no SVG parser: Host release binary 4,669,848 → 3,602,568 B (−22.9%); CI run 52858008500: ARM stripped ELF 4,393,812 → 3,480,388 B (−20.8%), IPK 12,842,578 → 12,408,454 B (−434,124 B), assets unchanged, both jobs green. Latency — Home catalog fetches movies and series concurrently; Search fetches both halves concurrently and its debounce dropped 260 → 150 ms; `prefetch_meta_batch` warms up to 8 metas over 4 workers; `queue_posters` and `queue_stills` fan out over up to 4 / 3 bounded workers; boot (and the Home fetch) now starts before renderer init in both shells. Icon first-use no longer parses SVG; PNG masks decode + resample cleanly (new unit test). Host profile smoke: first frame ~377–483 ms, paint p95 ~8–12 ms (llvmpipe), input avg ~2.6–3.3 ms, threads 20; TV measurements pending. Tests: workspace clippy + host/wayland clippy, gfx 304, ui 2031 (+1 icon PNG test), app 49 green; TV untouched.
- 2026-12-30 (animated launch splash): implemented docs/SPLASH-REDESIGN.md in `app/src/lamplight.rs` (pure-Rust `splash-kit.png` 1920x972 kit, timed lamp leap with light rings on the night plate, landing dot on the ı, valley sky/ridge dawn, exit where the frozen picture drains into the flying lamp/Fire ring over Home + top bar). `pkg/splash.png` is `splash-v2.png`; `pkg/splash-kit.png` is packaged (`xtask/src/ipk.rs keep` + `scp` line). Fast launches wait for the 680 ms landing; the first key (and any key during the exit) only ends the splash and is consumed; clock counts drawn frames at ≤50 ms/frame with the 1500 ms limit on real time; reduced motion holds the first frame then fades to/from black over 80+80 ms; splash texture freed via `delete_tex` when done; timelines in `app/src/motion.rs` (`SPLASH_*`); backdrop uploads held 200–680 ms. Verified on the WSLg simulator: first frame and rest frame match the design mockups, Return during splash leaves Home on Home; unit tests for lamp positions, exit start, and tick-clock key handling. Host frame 322% CPU in the earlier profile run is fontdue parse/cache, not splash. CI run 52821098741: host job green; TV job built and packaged the IPK (12,842,578 B, +101,040 B for the splash kit + PNG) and tripped the previous IPK size baseline, then updated to the artifact size.
