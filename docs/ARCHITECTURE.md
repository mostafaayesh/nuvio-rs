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
- [lg-luma](https://github.com/ecklf/lg-luma) — scaffolding patterns only:
  NDK flags, SDL bundling, Luna client, lifecycle, packaging, CI.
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
| pending    | App id: keep `space.nuvio.webos` (install replaces the JS app) vs a new id. Decide at S1 exit.                                              |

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
  boot are; the C shim stays either way.
- **Plugins:** QuickJS via `rquickjs` in-process, replacing the
  quickjs-emscripten worker; the plugin service's Luna-command surface and
  resource quotas are reimplemented on the embedded runtime (spike S5).
- **Later:** the JS companion service disappears into the binary; P2P moves to
  a Rust torrent engine + local HTTP origin (post-v1).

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
