# Vendored engine provenance

> **Status:** the `engine/` snapshot described below was removed from this
> repository. The layer crates under `crates/` were extracted from it (see the
> table in each crate's header) and are now maintained as Nuvio code. The
> snapshot's C, Python, Makefile and vendored-tool files were deleted, along with
> the pinned nanosvg and NDK helpers they used; the sections below are the
> historical record of what was taken and from where.

The native app builds on the engine crates of **Płyń (formerly PlxNative)**, an
unofficial native Plex client for LG webOS TVs. The project was taken as a pinned
snapshot so Nuvio could build on a proven native stack instead of re-deriving it.

## Snapshot

- Upstream: <https://github.com/GLinnik21/plx-native>
- Pinned commit: `7bbcf2494b4e9e19fa92dee7538515c1de768bce`
  ("CJK: wrap at character boundaries and embolden bold text (#1765)", 2026-12-19)
- Copied: 2026-12-18
- License: GPL-3.0-or-later (the parent Nuvio repository is GPL-3.0; compatible)

## What was copied

| Path                                                | Why                                                                                                                                                                                                                                                                                                                                                                                                                           |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rust-modules/`                                     | The cargo workspace: engine layer crates and platform crates                                                                                                                                                                                                                                                                                                                                                                  |
| `src/`                                              | The C boot shim (`main.c`, `starfish.c`, `ass.c`, …); host build scripts compile `src/svg.c`                                                                                                                                                                                                                                                                                                                                  |
| `locales/`                                          | i18n catalog sources read by the `os` crate build script                                                                                                                                                                                                                                                                                                                                                                      |
| `assets/`                                           | Small runtime assets                                                                                                                                                                                                                                                                                                                                                                                                          |
| `ci/`                                               | The full upstream directory (228 files): build and gate tooling — `deps.py` + `dependencies.json` stage the pinned downloads (nanosvg headers, ffmpeg, libass, sentry, NDK); `arm-cc.py` wraps the NDK compiler; `mkipk.py` assembles the IPK; `check-elf.sh`/`check-package.py` gate the artifact; `install-identities.json` and `allow/` are build/test inputs; `build-*.sh` + `patches/` cross-build the bundled libraries |
| `Makefile`, `mk/`                                   | Upstream build orchestration, reused verbatim for the ARM pipeline (`make setup-env`, `make ipk`)                                                                                                                                                                                                                                                                                                                             |
| `include/`                                          | The libass public header (`ass.h`), consumed by the C shim and the libass cross-build                                                                                                                                                                                                                                                                                                                                         |
| `tests/`                                            | Fixtures engine crates include at compile time (`include_str!`/`include_bytes!`: replay manifests, persistence samples, Dolby Vision/DTS/ASS binaries, demo-library JSON) plus the upstream TV device harness (`run.py` and friends)                                                                                                                                                                                          |
| `pkg/`                                              | Runtime data: fonts (`pkg/fonts/`, incl. `subs/manifest.json`), `le-roots.pem` (net tests), appinfo/icon/resources                                                                                                                                                                                                                                                                                                            |
| `ipkroot/`                                          | IPK control-file skeleton, needed for packaging                                                                                                                                                                                                                                                                                                                                                                               |
| `tools/`                                            | Upstream dev/build tooling the Makefile and ci scripts invoke directly (`disk-budget.py`, `build-gc.sh`, `tv-lock.sh`, `check-lock.py`, `fwcompat.py`, sim harnesses)                                                                                                                                                                                                                                                         |
| `LICENSE`, `LICENSING.md`, `THIRD-PARTY-NOTICES.md` | Upstream license and notices; must travel with the code                                                                                                                                                                                                                                                                                                                                                                       |

## What was deliberately not copied

- `tizen/` — platform-tizen helper scripts; Tizen is not a target of the
  native engine (the JS Tizen app stays).
- `docs/` (17 MB, mostly images), `site/`, `fuzz/`, `.github/` — reference
  material stays upstream; read it at the pinned commit URL.
- The `store` git submodule (`update = none`, private store-build crate).
- `RELEASE_LINE` — optional upstream trunk marker; the build scripts handle its
  absence.

## Direction change (2026-12-19)

The byte-identical snapshot policy above describes the bootstrap state. The
restructure (docs/ARCHITECTURE.md, "Restructure direction") extracts the
needed crates into Nuvio-owned code and deletes the upstream build system;
at that point this file is rewritten as an extraction provenance record
(pinned commit, extracted crates, patches applied per crate).

## Diff policy

`engine/` stays **byte-identical** to the pinned upstream snapshot. Nuvio
changes live in Nuvio-owned crates (`app/` and friends), not here. When
a change inside the engine becomes unavoidable, it is recorded below with its
reason, and the snapshot update procedure re-applies it.

### Recorded diffs

(none yet)

## Updating the snapshot

1. Pick a new upstream commit; note it here.
2. Re-copy the paths above over `engine/`.
3. Re-apply recorded diffs.
4. Re-run the host checks from [BUILD.md](BUILD.md) and record the result in
   [SPIKES.md](SPIKES.md) if a spike is active.
