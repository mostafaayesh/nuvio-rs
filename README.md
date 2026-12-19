# Nuvio native webOS app

The Nuvio TV app for LG webOS, rewritten in Rust as a native application.
It does not run in the TV's Chromium: the interface is drawn on the GPU and
video goes to the TV's own hardware decoder. The Samsung Tizen and mobile
variants remain JavaScript, in the
[NuvioTVSmart](https://github.com/NuvioMedia/NuvioTVSmart) repository.

Status: **Phase 0 — de-risking spikes.**

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — decisions, target
  architecture, phase plan, known gaps.
- [docs/SPIKES.md](docs/SPIKES.md) — Phase 0 spike tracker.
- [docs/BUILD.md](docs/BUILD.md) — build host setup (WSL2, NDK, simulator).
- [docs/VENDOR.md](docs/VENDOR.md) — provenance of the vendored engine.

## Requirements

- A Linux build host. On Windows, use WSL2 (Ubuntu); see BUILD.md for what
  runs where (the x86_64 WSL host covers checks, tests and the simulator — TV
  cross-builds need an arm64 Linux or macOS host).
- Rust via `rustup`; the pinned toolchain comes from
  `engine/rust-modules/rust-toolchain.toml`.
- For TV builds only: the webOS NDK (webosbrew `native-toolchain`).

## Layout

- `engine/` — pinned snapshot of the upstream native engine (plx-native,
  GPL-3.0-or-later) this app builds on. Byte-identical to upstream; see
  [docs/VENDOR.md](docs/VENDOR.md).
- `app/` — the Nuvio application crate (screens, data layer, addon logic),
  entering through the engine's `hosted-entry` seam. Lands with Phase 1.
- `docs/` — architecture decisions, spike tracker, build guide, provenance.

## Building

See [docs/BUILD.md](docs/BUILD.md). The short version: `cargo check` from
`engine/rust-modules` on the host; cross-build to `armv7-unknown-linux-gnueabi`
with the webOS NDK on an arm64/macOS host for the TV IPK.

## References

- [Płyń / plx-native](https://github.com/GLinnik21/plx-native) — the native
  media engine this app is built on (GPL-3.0).
- [lg-luma](https://github.com/ecklf/lg-luma) — native Rust webOS app
  scaffolding patterns (NDK flags, SDL bundling, Luna client, packaging, CI).
- [webosbrew native-toolchain](https://github.com/webosbrew/native-toolchain) —
  the unofficial webOS NDK.

License: GPL-3.0-or-later. Vendored engine code carries its own notices in
`engine/`.