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
- [docs/BUILD.md](docs/BUILD.md) — build, checks and the development workflow.
- [docs/VENDOR.md](docs/VENDOR.md) — provenance of the vendored layer crates.

## Requirements

- A Linux build host. On Windows, use WSL2 (Ubuntu); see
  [docs/BUILD.md](docs/BUILD.md) for what runs where.
- Rust via `rustup`; the pinned toolchain comes from `rust-toolchain.toml`.
- For TV builds only: the webOS NDK (webosbrew `native-toolchain`), which
  `cargo xtask tv` fetches on linux-aarch64.

## Layout

- `app/` — the application binary.
- `crates/` — the layer crates (base, machine, os, gfx, net, ui, media and
  platform crates) and their tests.
- `xtask/` — repo build tasks (`check`, `sim`, `tv`, `ipk`, `deploy`) and the
  ARM linker driver `nuvio-arm-cc`.
- `pkg/`, `assets/`, `locales/`, `tests/fixtures/` — data the app ships or
  tests against.
- `docs/` — architecture decisions, spike tracker, build guide, provenance.

## Building and checking

```sh
cargo xtask check        # fmt, clippy (-D warnings) and the test suite
cargo xtask sim          # run the desktop simulator
cargo xtask tv           # armv7 TV build (linux-aarch64 fetches the NDK)
```

See [docs/BUILD.md](docs/BUILD.md) for the full list and the host setup.

## References

- [Płyń / plx-native](https://github.com/GLinnik21/plx-native) — the native
  media engine the layer crates descend from (GPL-3.0).
- [webosbrew native-toolchain](https://github.com/webosbrew/native-toolchain) —
  the unofficial webOS NDK.

License: GPL-3.0-or-later.
