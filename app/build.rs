//! The app binary's link configuration.
//!
//! Host: nothing is printed — the shell-sdl and gfx crates' `host_link` emission already
//! covers the desktop graph (SDL2, SDL2_ttf, GL), and build-script `rustc-link-lib` lines
//! flow to every binary that depends on the crate, so duplicating them here would only
//! invite the two sources to disagree.
//!
//! TV (`armv7`, `target_arch = "arm"`): upstream's Makefile linked the staticlib itself and
//! `host_link::emit` prints no link lines for ARM — but this binary links in one `cargo
//! build` step (xtask tv), so the NDK library set rides here instead. The list mirrors the
//! Makefile's `LIBS_REAL`, narrowed to what the current dependency graph actually references
//! (base/machine/ui are pure Rust; shell-sdl brings SDL2 + SDL2_ttf; gfx brings GLESv2).
//! The libraries resolve from the NDK sysroot: `CC` is `ci/arm-cc.py`, which passes
//! `--sysroot`, so no `-L` is needed.
//!
//! `nuvio_platform_webos` joins the graph under the `wayland` feature (the S2 URI probe harness),
//! and its set — luna-service2, glib-2.0, wayland-client — rides in the ARM list below. The feed
//! backend would add `-lplayerAPIs -lpf-1.0` (LIBS_REAL's `PLAYBACK_HAS_FEED` half); the URI route
//! does not link them. libcurl and libAcbAPI stay dlopen'd forever: their SONAMEs
//! move across firmwares (libAcbAPI is DELETED on webOS 5), and a DT_NEEDED entry for a
//! library that does not exist kills the process at exec(), before main.

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if target_arch != "arm" {
        return;
    }
    for lib in [
        "SDL2",
        "SDL2_ttf",
        "GLESv2",
        // nuvio_platform_webos (LS2 bus) over the Wayland shell: the URI probe's transport and the
        // exported-window video plane. libcurl and libAcbAPI stay dlopen'd (see the header).
        // -lplayerAPIs / -lpf-1.0 are Feed-only and not linked for the URI route.
        "luna-service2",
        "glib-2.0",
        "wayland-client",
    ] {
        println!("cargo:rustc-link-lib=dylib={lib}");
    }
}
