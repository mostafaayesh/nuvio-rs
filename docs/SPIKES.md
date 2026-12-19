# Phase 0 spike tracker

Each spike produces a verdict recorded here. S2 is the gate for the whole
rewrite: if the hardware sink cannot take what Nuvio's sources serve, the
fallback design is chosen before any app code is written.

| Spike | Question                                       | Status      |
| ----- | ---------------------------------------------- | ----------- |
| S1    | Does a vendored engine build and boot on a TV? | in progress |
| S2    | Can the hardware sink play Nuvio's streams?    | not started |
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
  [VENDOR.md](VENDOR.md)); workspace scaffold and docs committed.
- Next: host `cargo check` of the engine crates on WSL2 (x86_64), starting
  with `plx_base` and walking up the layer graph; then the Nuvio app crate
  through `hosted-entry`; then a TV deploy.

**Verdict.** (pending)

## S2 — playback (the gate)

**Question.** Can `platform-webos`'s Starfish/ACB sink play what Nuvio's
sources actually serve: debrid direct HTTP URLs (seek, audio tracks, resume),
HLS manifests, DASH, and ClearKey-protected streams?

**Test matrix** (to fill as streams are identified): URL type × codec/container
× seek behavior × audio track × subtitle sidecar.

**Verdict.** (pending)

## S3 — audio transcode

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
