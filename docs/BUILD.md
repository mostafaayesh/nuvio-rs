# Build host setup

## Host matrix

| Host                       | Checks / unit tests / simulator | TV (armv7) cross-build |
| -------------------------- | ------------------------------- | ---------------------- |
| WSL2 Ubuntu x86_64 (local) | yes                             | **no** — no NDK asset  |
| GitHub `ubuntu-24.04-arm`  | yes                             | yes                    |
| macOS (arm64 or x86_64)    | yes                             | yes                    |

The webosbrew `native-toolchain` publishes NDK SDK assets for `darwin-x86_64`,
`darwin-arm64` and `linux-aarch64` only. TV builds therefore run on an arm64
Linux or macOS host; the local x86_64 WSL host covers everything up to and
including the desktop simulator.

## Local (WSL2 Ubuntu)

1. `rustup` is required; the pinned toolchain installs itself from
   `engine/rust-modules/rust-toolchain.toml` (channel 1.100.1, with the
   `armv7-unknown-linux-gnueabi` target std).
2. Host link libraries are needed to **link** host test binaries and the
   simulator (not for `cargo check`):

   ```sh
   sudo apt install -y pkg-config libsdl2-dev libsdl2-ttf-dev libgl1-mesa-dev
   ```

3. Build from the workspace root:

   ```sh
   cd native/engine/rust-modules
   cargo check -p plx_base          # first validation: leaf crate
   ```

   On `/mnt/c` checkouts, keep build artifacts off the 9P mount:

   ```sh
   export CARGO_TARGET_DIR="$HOME/nuvio-target"
   ```

4. The ARM rustflags (cortex-a9, `-neon`, `-soft-float` → VFP, frame pointers)
   are bound in `engine/rust-modules/.cargo/config.toml`; never pass a partial
   `RUSTFLAGS` environment variable — it replaces that list wholesale and
   produces binaries that SIGILL on the TV.

## TV cross-build (arm64 Linux or macOS)

1. Download the NDK from the
   [webosbrew native-toolchain releases](https://github.com/webosbrew/native-toolchain/releases)
   (`webos-d7ed7ee.6` tag; pick the asset for your host), extract, and run its
   `relocate-sdk.sh`.
2. Point the build at it (`WEBOS_SDK`, matching the upstream Makefile's
   convention: `$(HOME)/webos-ndk/arm-webos-linux-gnueabi_sdk-buildroot`).
3. Cross-build target: `armv7-unknown-linux-gnueabi` (prebuilt std; stable
   toolchain; no nightly, no `build-std`).
4. Linking the final television binary (C shim + staticlib, SDL-webOS runtime
   in `lib/` via `$ORIGIN` rpath) follows the upstream Makefile's `$(RUST_LIB)`
   pattern; Nuvio's own packaging orchestration lands with the S1 IPK work.

## Simulator

Verified 2026-12-18 on WSL2 x86_64 under WSLg. Build and run:

```sh
cd native/engine/rust-modules
export CARGO_TARGET_DIR="$HOME/nuvio-target"
cargo build -p plx_platform_desktop --features sim
export PLXNATIVE_APP_DIR="$HOME/dev/NuvioTVSmart/native/engine/pkg" # fonts + icons
export PLXNATIVE_RUNTIME_DIR=/tmp/nuvio-sim-1                      # per-instance root
"$CARGO_TARGET_DIR/debug/plxnative-sim"
```

- With no PMS host argument it boots the sign-in QR flow; pass a **numeric IP**
  (`plxnative-sim 192.168.1.50`) — there is no DNS resolver, on desktop or TV.
  `engine/tests/mock_pms.py` serves the demo library for a full loop.
- No video off-device, by design: playback lands on the "no video path"
  failure read-out.
- Healthy-run evidence: `$PLXNATIVE_RUNTIME_DIR/plxnative-events.log`
  heartbeats (`loop=… route=… fps=… sim=1`) plus `plxnative-diag.log` dir
  checks. Stop with `pkill -f plxnative-sim`.
