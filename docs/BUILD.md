# Build and development

Everything is Rust: the workspace, the build tasks (`xtask`) and the ARM linker
driver (`nuvio-arm-cc`). There is no Makefile, Python or C in the tree.

## Host matrix

| Host                       | Checks / tests / simulator | TV (armv7) cross-build |
| -------------------------- | -------------------------- | ---------------------- |
| WSL2 Ubuntu x86_64 (local) | yes                        | only with `WEBOS_SDK` set to an NDK you extracted yourself |
| GitHub `ubuntu-24.04-arm`  | yes                        | yes (CI `tv` job)      |
| macOS (arm64 or x86_64)    | yes                        | not wired (no `xtask` NDK fetch) |

The webosbrew `native-toolchain` is pinned only for `linux-aarch64` in
`xtask/src/ndk.rs`. `xtask tv` and `ipk` run on Linux; on Windows run them in WSL.

## Setup

1. Install `rustup`. The pinned toolchain (`rust-toolchain.toml`, Rust 1.100.1
   with `rustfmt`, `clippy` and the `armv7-unknown-linux-gnueabi` std) installs
   itself on first use.
2. Host link libraries are needed to **link** test binaries and the simulator
   (not for `cargo check`):

   ```sh
   sudo apt install -y pkg-config libsdl2-dev libgl1-mesa-dev
   ```

3. On `/mnt/c` checkouts, keep build artifacts off the 9P mount:

   ```sh
   export CARGO_TARGET_DIR="$HOME/nuvio-target"
   ```

## Checks (run before pushing)

| Command                          | What it runs                                                         |
| -------------------------------- | -------------------------------------------------------------------- |
| `cargo xtask check`              | `fmt --check`, clippy over every target with `-D warnings`, the Wayland app clippy, `cargo test --workspace` |
| `cargo fmt --all -- --check`     | formatting only                                                      |
| `cargo clippy --workspace --all-targets -- -D warnings` | lints only                                            |
| `cargo test --workspace`         | the host test suite                                                  |
| `cargo xtask quality`          | cheap source/artifact metrics against `docs/quality-baseline.txt`     |
| `cargo xtask quality --check`  | enforce ownership/complexity/dependency/IPK ratchets (CI)             |
| `cargo xtask quality --update-baseline` | deliberately rewrite `docs/quality-baseline.txt`            |
| `cargo xtask profile`          | fixed desktop benchmark (paint CPU/latency/CPU/memory) vs optional `docs/profile-baseline.txt` (removed pending Phase 2 scenes); `--runs N`, `--fresh` (per run), `--update-baseline` (needs WSLg display) |
| `cargo deny check licenses bans sources` | license, duplicate-crate and source policy (`deny.toml`); needs `cargo-deny` installed |

Lint policy: the workspace inherits `warnings = "deny"` and the clippy lints in
the root `Cargo.toml` (`dbg_macro`, `todo`, `unimplemented`, plus the complexity
thresholds `too_many_lines`, `too_many_arguments`, `cognitive_complexity`,
`type_complexity`). Vendored crates opt out in their own source. Existing
legacy long functions use `#[expect(..., reason = "...")]` so fixing one removes
the allowance automatically. Safe Nuvio crates forbid `unsafe` at the crate
root: `xtask` and `nuvio-arm-cc` forbid `unsafe` outright. Full baseline and
optional local tools (rust-code-analysis, geiger, machete, deny, nextest,
llvm-cov, mutants, bloat/llvm-lines): `docs/QUALITY-BASELINE.md`.

## TV cross-build (`cargo xtask tv`)

`xtask tv [--tvdev]` does three things:

1. Finds the webOS NDK at `$WEBOS_SDK` (default
   `~/webos-ndk/arm-webos-linux-gnueabi_sdk-buildroot`). If its gcc is missing,
   on linux-aarch64 it downloads the pinned archive with `curl`, checks its
   SHA-256, unpacks it with `tar` and runs its `relocate-sdk.sh`.
2. Builds `nuvio-arm-cc` (`xtask/src/bin/nuvio-arm-cc.rs`) and points cargo's
   `CC`, `AR` and linker at it. The driver forwards to the NDK gcc and, for a
   link, adds `-tno-glibc-polyfill`, writes `<output>.link.map`,
   `<output>.link.trace` and `<output>.link.json` beside the ELF, and rejects the
   link if those inputs name the glibc-polyfills archive.
3. Runs `cargo build --workspace --exclude xtask --target armv7-unknown-linux-gnueabi`
   (`--release` or `--profile tvdev`) and prints the binary's path.

The ARM codegen flags live only in `.cargo/config.toml`. Do not set a partial
`RUSTFLAGS` environment variable: it replaces that list and produces binaries
that SIGILL on the TV.

Then `cargo xtask ipk [--tvdev]` writes `target/ipk/<id>_<version>_arm.ipk`.

## Simulator

```sh
cargo xtask sim            # builds nuvio-app and runs it with PLXNATIVE_APP_DIR=pkg/
cargo xtask sim -- ARGS    # extra arguments go to the app
```

No local Rust build is needed to run the desktop simulator: every `native-webos` CI run uploads
`nuvio-host-linux-x86_64` (`target/debug/nuvio`, x86_64 Linux). Download it with
`gh run download <run-id> -R mostafaayesh/nuvio-rs -n nuvio-host-linux-x86_64` and run it under
WSLg (`PLXNATIVE_APP_DIR=$PWD/pkg XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir WAYLAND_DISPLAY=wayland-0 DISPLAY=:0 ./nuvio`).
The armv7 TV binary/IPK is likewise built only in CI (`nuvio-webos-ipk` artifact). If you do build
locally on WSL, put the target directory on the Linux filesystem (`CARGO_TARGET_DIR=$HOME/nuvio-target`)
instead of `/mnt/c`.

The host simulator draws the UI and exercises navigation/catalog/TorBox list+search. It cannot
play video (no hardware Starfish/URI media service); playback and real TorBox cloud checks run on
the TV.

- With no PMS host argument it boots the sign-in flow; pass a **numeric IP**
  (`nuvio 192.168.1.50`), since there is no DNS resolver on desktop or TV.
- No video off-device, by design.

## Installing on the TV

`cargo xtask deploy` prints the `ssh` and `scp` commands for `$TV_IP` and runs
nothing. It assumes an ssh key authorized for `root` on the TV; a password
prompt is the normal fallback.

## Dependency and licence policy

`deny.toml` allows the permissive licenses present in the lock file. The
workspace crates are GPL-3.0-or-later and unpublished, so the license check
ignores them. A new license or a source outside crates.io fails the check until
it is reviewed and added on purpose. Advisory checks are run by hand with
`cargo deny check advisories`; they need network access to the advisory database.
