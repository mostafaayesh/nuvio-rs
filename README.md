# Nuvio native webOS app

The Nuvio TV app for LG webOS, rewritten in Rust as a native application.
It does not run in the TV's Chromium: the interface is drawn on the GPU and
video goes to the TV's own hardware decoder. The Samsung Tizen and mobile
variants remain JavaScript, in the
[NuvioTVSmart](https://github.com/NuvioMedia/NuvioTVSmart) repository.

Status: **Phase 1 foundation + first service slice (direct TorBox).**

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

## TorBox (first service integration)

Direct TorBox replaces the add-on's debrid-resolution half; Stremio/Comet stream addons are optional
and deferred. The native client (`crates/data/src/torbox.rs`) covers device sign-in, API-key
validation, cache checks, `createtorrent`, `mylist`/files, `requestdl` and usenet/web download links.

- **Home → Movies / Series** loads Cinemeta's Popular catalog (title, year, IMDb rating) and a
  title detail page (`nuvio_data::fetch_catalog` / `fetch_meta`, background thread).
- The detail page's **Find TorBox copies** matches the title and year against your TorBox cloud
  downloads and lists up to three matches; selecting a match streams it.
- **Home → TorBox → Sign in with TorBox** shows a code and verification URL; the screen waits for
  authorization and then loads your TorBox cloud library. Signed in, it offers **Open library**,
  **Search library**, **Refresh library** and **Sign out**.
- **TorBox library** lists torrents, usenet and web downloads (`/downloads/mylist`, 7 per page,
  Up/Down pages through the list, type/size/state shown). **Search library** opens an on-screen
  keyboard (D-pad grid; A-Z, 0-9, Space, Del, Clear, Search, Cancel) and calls
  `/downloads/search`; results appear in the same library list.
- Selecting an item (or a detail match) picks its largest video file, calls `requestdl` for that
  item type and hands the link to the hardware URI player through an exported window. Playback is
  TV-only; the desktop host reports that inline.
- API key instead of device sign-in: set `NUVIO_TORBOX_API_KEY` in the environment, or write the
  key (single line, mode `0600`) to `/media/developer/space.nuviors.webos-torbox.key` on the TV.
  `NUVIO_TORBOX_KEY_FILE` overrides the key-file path.

## References

- [Płyń / plx-native](https://github.com/GLinnik21/plx-native) — the native
  media engine the layer crates descend from (GPL-3.0).
- [webosbrew native-toolchain](https://github.com/webosbrew/native-toolchain) —
  the unofficial webOS NDK.

License: GPL-3.0-or-later.
