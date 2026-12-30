//! The app binary's link configuration.
//!
//! Host: nothing is printed — the shell-sdl and gfx crates' `host_link` emission already
//! covers the desktop graph (SDL2 window only; text is pure Rust via fontdue), and
//! build-script `rustc-link-lib` lines flow to every binary that depends on the crate, so
//! duplicating them here would only invite the two sources to disagree.
//!
//! TV (`armv7`, `target_arch = "arm"`): `host_link::emit` prints no link lines for ARM, and this
//! binary links in one `cargo build` step (xtask tv, which builds `--no-default-features`), so
//! the NDK library set rides here. The list is what the dependency graph actually references
//! (base/machine/ui are pure Rust; the desktop-only `shell-sdl` crate is not in the TV graph;
//! gfx brings GLESv2). The libraries resolve from the NDK sysroot: the linker is
//! `nuvio-arm-cc` (xtask/src/bin/nuvio-arm-cc.rs), which passes `--sysroot`, so no `-L` is
//! needed.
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
    println!("cargo:rerun-if-changed=../pkg/appinfo.json");
    println!("cargo:rerun-if-changed=../pkg/appinfo.json");
    let app_version = std::fs::read_to_string("../pkg/appinfo.json")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                (key.trim().trim_matches('"') == "version").then(|| {
                    value
                        .trim()
                        .trim_end_matches(',')
                        .trim_matches('"')
                        .to_owned()
                })
            })
        })
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=NUVIO_APP_VERSION={app_version}");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if target_arch != "arm" {
        return;
    }
    for lib in [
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
