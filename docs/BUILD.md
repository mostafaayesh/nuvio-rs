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
   cd engine/rust-modules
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
cd engine/rust-modules
export CARGO_TARGET_DIR="$HOME/nuvio-target"
cargo build -p plx_platform_desktop --features sim
export PLXNATIVE_APP_DIR=/path/to/nuvio-rs/engine/pkg       # fonts + icons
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

## C shim — what survives into the pure-Rust binary

Analyzed 2026-12-19 (`engine/src/*.c` + the Makefile link rule): the shim is
a thin bootstrap, not the app — SDL init, the event loop and input are all
Rust inside `plex_run`. For Nuvio's single Rust binary:

| File                                                  | Verdict                                                                                                                                                                                                                                                                          |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `main.c`                                              | Replace with Rust `main()`: log fds (O_NOFOLLOW, fstat-verified), `dup2` stderr, crash-tracer arming — reproducible 1:1                                                                                                                                                          |
| `starfish.c`                                          | Replace with hand-written FFI + the one `#[export_name]` interposer the firmware resolves (`_ZN17StarfishMediaAPIs20callbackFunctionHookEixPKc`, preempted via `--export-dynamic-symbol`, real impl via `RTLD_NEXT`). **Highest-risk piece: a mistake bricks the playback path** |
| `video_plane.c`                                       | **PORTED (2026-12-19, `99328eb`)** — pure Rust at `crates/platform-webos/src/webos/video_plane.rs`: dlopen/dlsym dual resolution, the full verb set, the slot/task-id disciplines; `video_sink`'s `sys` block re-exports from it                                                                                                                                        |
| `ass.c`/`ass_fonts.c`/`ass_text.c`                    | Already NOT in the app ELF — built as `libass-plx.so.0` and dlopen'd by Rust; keep the recipe or rebind libass directly                                                                                                                                                          |
| `crashtrace.c`                                        | Replaceable, but C is the safe choice for signal discipline (async-signal-safe tracer); revisit later                                                                                                                                                                            |
| `exit.c`                                              | **Keep C** — ~2 lines; the `__builtin_return_address` interposer is not portable in Rust                                                                                                                                                                                         |
| `access.c`                                            | Keep or Rust-ify (Realtek libmali `/tmp/API_PRINT` probe interposer, ~30 lines, 7–8 ms/frame win)                                                                                                                                                                                |
| `svg.c`                                               | Drop via build-time icon rasterization (or `usvg` — note: pure-Rust raster crates clash with the `-neon` flag)                                                                                                                                                                   |
| `sentry_context.c`, `gpdebug.c`, `compat/getauxval.c` | Drop — the Sentry setup is not inherited, debug allocator is excluded anyway, modern NDKs provide `getauxval`                                                                                                                                                                    |

Link facts to preserve: ET_EXEC non-PIE; `-lSDL2 -lSDL2_ttf -lGLESv2
-lluna-service2 -lglib-2.0 -lwayland-client` (+ `-lplayerAPIs -lpf-1.0`
where the feed backend needs them); libcurl and libAcbAPI stay dlopen'd
(their SONAMEs move across firmwares); the three exported-dynamic-symbol
roots are the mangled hook, `exit` and `access`.

Bottom line: a single Rust binary with hand-written (bindgen-free) FFI over
the existing `dynlib` mechanism, plus ≤100 lines of C interposers compiled
with `cc` until icon rasterization moves to build time.

Status (2026-12-19): `video_plane.c` is ported (table above). Next:
`starfish.c` — the dlsym'd C++ verbs (`Feed`'s sret `std::string` pair,
`_ZNSsD1Ev`), the link-time mangled verbs (`SMP_Play/Unload/Pause/flush/
Seek/setVolume/pushEOS/setTimeToDecode/notifyForeground/isLoadCompleted`
and the `CP_*` pipeline verbs), and the callback-gate interposer (slot
table, epoch/inflight accounting, `RTLD_NEXT` + `dladdr` ownership checks,
the issue-#74 load window) — the highest-risk piece, landing after the
IPK/TV loop is up.
