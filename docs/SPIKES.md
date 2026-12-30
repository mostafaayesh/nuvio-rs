# Phase 0 spike tracker

Each spike produces a verdict recorded here. S2 is the gate for the whole
rewrite: if the hardware sink cannot take what Nuvio's sources serve, the
fallback design is chosen before any app code is written.

| Spike | Question                                       | Status      |
| ----- | ---------------------------------------------- | ----------- |
| S1    | Does a vendored engine build and boot on a TV? | in progress |
| S2    | Can the hardware sink play Nuvio's streams?    | in progress |
| S3    | Can ffmpeg transcode audio on-device?          | not started |
| S4    | Does the usenet path feed the sink?            | not started |
| S5    | Does QuickJS run Nuvio's plugins in-process?   | not started |

## S1 — hello-native

**Question.** Does the vendored engine snapshot build on the host, and can a
minimal Nuvio-owned binary boot on a webOS TV (window, remote keys,
`registerApp` lifecycle) installed via Homebrew Channel and dev-manager on a
Developer Mode TV?

**Progress.**

- 2026-12-18: engine snapshot vendored (commit `7bbcf24`, see
  [VENDOR.md](VENDOR.md)); workspace scaffold and docs committed
  (`16f56539`, `3a81617e` on `feat/webos-rust-native`).
- 2026-12-18: host baseline verified — WSL2 x86_64 auto-installed the pinned
  toolchain 1.100.1 from `rust-toolchain.toml`; `cargo check -p plx_base`
  passed (9.7 s).
- In progress: building the desktop simulator (`plx_platform_desktop --features
sim`) on WSL — compiles the full UI/media stack and runs under WSLg. Needs
  `libsdl2-dev` (window only; text is pure Rust via fontdue), `libgl1-mesa-dev` on the host.
- 2026-12-18: first sim build compiled every engine crate except the root app
  crate, which `include_str!`s `tests/replay-historical-profiles.json` at
  build time. Vendored `tests/` and `pkg/` (minus the 13 MB CJK font);
  rebuild in progress.
- 2026-12-18: **simulator verified on host.** The rebuild compiles clean and
  the binary boots the real UI loop under WSLg — sign-in route, event log
  heartbeating `loop=… route=login fps=126 sim=1`, remote FIFO and state dir
  created, diag dir checks green. Engine tree verified byte-complete against
  upstream (`0` missing files across all vendored subtrees). TV-side
  verification — S1's actual goal — still needs a TV plus an arm64/macOS
  build host.
- 2026-12-18: host test tier started — `plx_base` 275/282 pass; the 7
  `fontcov` failures were the then-excluded CJK font, now vendored; rerun
  queued. Device path decided: the user's rooted LG TV for testing, armv7
  cross-builds on GitHub Actions `ubuntu-24.04-arm`.
- 2026-12-18: host test tier 1 **green** — `cargo test -p plx_base -p plx_machine`:
  282/282 and 117/117 passing (fontcov CJK tests included once `appfont-cjk.ttf`
  was vendored), doc-tests clean. WSL2 x86_64.
- 2026-12-18: upstream build system vendored (`Makefile`, `mk/`, full `ci/`) as
  the blueprint for the ARM pipeline; upstream's `build-package.yml` workflow
  read as the reference for our CI job.
- 2026-12-19: ARM CI bring-up. Run 1: `ci/arm-cc.py: Permission denied` — the
  Windows copy dropped git's exec bits; restored for every vendored script
  (`87ed403`). Run 2: `tools/disk-budget.py` missing — the Makefile's
  disk-preflight reaches into `tools/`; vendored the full directory with exec
  bits. CI now triggered and watched through `gh`.
- 2026-12-19: **green ARM run** — CI run 50437223160 packaged the IPK in 8m15s:
  NDK → armv7 staticlib → C-shim link → mkipk → ELF + packaging gates →
  artifact. The toolchain and packaging path are proven end to end. The
  reference package (`dist/com.beb.plxnative.debug_0.10.0_arm.ipk`, 24.2 MB,
  sha256 `a63b4f35…7867ce`) is the upstream Plex app under the debug id —
  install evidence for S1's device half, not a Nuvio product.
- Next: install the reference IPK on the rooted TV and verify boot (S1's
  device half), then the restructure (docs/ARCHITECTURE.md) replaces the
  Makefile path with Nuvio's own build system and app crate.

**Verdict.** (pending)

## S2 — playback (the gate)

**Question.** Can `platform-webos`'s Starfish/ACB sink play what Nuvio's
sources actually serve: debrid direct HTTP URLs (seek, audio tracks, resume),
HLS manifests, DASH, and ClearKey-protected streams?

**Test matrix** (to fill as streams are identified): URL type × codec/container
× seek behavior × audio track × subtitle sidecar.

**Progress.**

- 2026-12-20: runbook written in [S2-PLAYBACK.md](S2-PLAYBACK.md) (research only, no
  production code). The exported window id reaches the sink on both routes: the URI route's
  `build_load` `windowId` and the Feed route's `with_window_id` splice. The URI route is the
  first target. Before a device run: install the webos-wayland id into `video_plane.rs`
  (currently SDL-only), add the `luna-service2`/`glib`/`wayland-client` link flags, and note
  that ClearKey has no code path yet. Verdict pending.

- 2026-12-23: harness implemented per §3: `app/src/s2.rs` (`NUVIO_S2=<url>`,
  `NUVIO_S2_VARIANT=atload|drive|late|none`), `video_plane::install_exported_window`, optional
  `nuvio_os`/`nuvio_play_uri`/`nuvio_platform_webos` deps under `wayland`, and the ARM link list
  (`luna-service2`, `glib-2.0`, `wayland-client`). Host `xtask check` green; armv7 CI link and the
  on-TV run are next. Verdict pending.

- 2026-12-24: on-TV URI route pass: direct 1080p MP4 and HLS TS (`load=ok playing=yes
  currentTime_advanced=yes window=exported`, pause/seek work); 4K HEVC HDR10 (`hdrType=HDR10`),
  HLG (`hdrType=HLG`), Dolby Vision profile 8.1 (`hdrType=DolbyVision`, `hvc1` + `dvvC`), and
  Dolby Atmos E-AC-3 JOC all play. The app surface must commit alpha 0 so the video plane below
  shows through (`c751034`). ClearKey remains blocked (no code path/DRM input); Feed route not
  started. Details in [S2-PLAYBACK.md §0.1](S2-PLAYBACK.md#01-on-tv-results-2026-12-24-rooted-oled65b4pua-webos-924).

**Verdict.** **Partial pass** — URI route (a) direct and (b) HLS pass on the hardware sink,
including 4K HDR10/HLG, Dolby Vision profile 8.1 and Atmos; (c) ClearKey still pending (no code
path). Feed route stays deferred.

## S3 - audio transcode

**Question.** Cross-built ffmpeg (upstream `ci/build-ffmpeg.sh` pattern) can
transcode DTS/TrueHD/FLAC to AC3 on-device and feed the sink, matching the JS
companion's `audioTranscode*` behavior.

**Verdict.** (pending)

## S4 — usenet

**Question.** An NNTP client plus a local HTTP origin with Range support feeds
the sink, matching today's `js/core/usenet` behavior (selection, stats,
resume).

**Verdict.** (pending)

## S5 — plugins

**Question.** `rquickjs` (QuickJS compiled for `armv7-unknown-linux-gnueabi`)
runs existing Nuvio JS plugins in-process, with the plugin service's
Luna-command surface and resource quotas reimplemented on top.

**Verdict.** (pending)
