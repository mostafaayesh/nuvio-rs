//! Link configuration for everything cargo itself LINKS on the developer's own machine, shared by
//! the build script of every package that links a host executable (the application's and the layer
//! crates' `--test` binaries, and the desktop platform crate's simulator): each produces one that
//! reaches the `extern "C"` GL and SDL_ttf declarations in `gfx`. A `cargo:rustc-link-*` line
//! reaches only the package whose build script prints it (`rustc-link-lib` also flows to the
//! packages that depend on it).
//!
//! A no-op for the build that ships: the television binary is linked by cargo too, with the NDK
//! library set in `app/build.rs`, and this module emits nothing for it.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Emit the host link configuration.
pub fn emit() {
    // The television target is the one build that wants none of this. It is identified by
    // ARCHITECTURE rather than by the full triple: the target is `armv7-unknown-linux-gnueabi`
    // (`target_arch = "arm"`), while every host that runs this crate's tests is `aarch64` or
    // `x86_64`.
    //
    // Read from `CARGO_CFG_TARGET_ARCH` rather than `cfg!`, because a build script is compiled for
    // the HOST: its own `cfg!` would answer for the script, not for the crate being built.
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if target_arch == "arm" {
        return;
    }

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    if let Some(libdirs) = sdl_search_paths(&target_os) {
        for libdir in libdirs {
            println!("cargo:rustc-link-search=native={}", libdir.display());
        }
    } else {
        // Not fatal — a system-wide install may need no extra search path.
        println!(
            "cargo:warning=host link: could not discover SDL2/SDL2_ttf with the platform package \
             manager; relying on the default linker search path"
        );
    }

    println!("cargo:rustc-link-lib=dylib=SDL2");
    println!("cargo:rustc-link-lib=dylib=SDL2_ttf");

    match target_os.as_str() {
        "macos" => {
            // GL entry points come from the framework. The simulator asks for a 4.1 core context;
            // see `app.rs`'s context-attribute branch for why it cannot ask for GLES2 here.
            println!("cargo:rustc-link-lib=framework=OpenGL");
        }
        _ => {
            println!("cargo:rustc-link-lib=dylib=GL");
        }
    }
}

/// SDL library directories supplied by the host's package manager.
///
/// A successful pkg-config query may return no `-L` flags because the libraries live on the
/// linker's default path. That is still discovery success, represented by `Some(vec![])`, so a
/// normal Linux install does not emit a misleading Homebrew warning.
fn sdl_search_paths(target_os: &str) -> Option<Vec<PathBuf>> {
    if target_os == "linux" {
        if !Command::new("pkg-config")
            .args(["--exists", "sdl2", "SDL2_ttf"])
            .status()
            .ok()?
            .success()
        {
            return None;
        }
        let mut paths = Vec::new();
        for package in ["sdl2", "SDL2_ttf"] {
            // Query the raw variable rather than parsing shell-escaped `-L` flags: prefixes may
            // legitimately contain spaces.
            let out = Command::new("pkg-config")
                .args(["--variable=libdir", package])
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            let path = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim());
            if !path.as_os_str().is_empty() && !paths.contains(&path) {
                paths.push(path);
            }
        }
        return Some(paths);
    }

    if target_os != "macos" {
        return None;
    }
    let out = Command::new("brew").arg("--prefix").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let prefix = String::from_utf8(out.stdout).ok()?;
    let libdir = Path::new(prefix.trim()).join("lib");
    libdir.is_dir().then(|| vec![libdir])
}
