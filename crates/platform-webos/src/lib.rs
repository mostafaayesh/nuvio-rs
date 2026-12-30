//! Nuvio's webOS platform: everything that exists only because the target is an LG television
//! running webOS.
//!
//! Extracted from the vendored plx-native platform crate (`engine/`, upstream 7bbcf24) during the
//! restructure: the Plex-facing entry (`plex_run`, the host-facade `PLATFORM` table, the window
//! shell and frame-probe impls) stayed behind in `engine/` — Nuvio's own entry and platform
//! composition land with the app crate. What came across is the television's code:
//!
//! - [`port`]: the `nuvio_os::tv::Services` table, the install-directory constant and the
//!   interface-resolution helpers;
//! - [`system`]: the LG half of the window (the Wayland surface, the opaque region, the pointer,
//!   the LS2 bus pump, the frame-probe clock) and the two steps around `SDL_Init`;
//! - [`webos`]: the television's identity, capability probe, repair, toast, updater and the
//!   Starfish/ACB video sink;
//! - [`keymanager`]: the public LS2 key stores (keymanager3, the legacy Palm service, or
//!   unavailable).

// Vendored engine crate — exempt from the clippy gate until rewritten as Nuvio-owned code.
// The inherited code predates clippy 1.100's much stricter defaults and violates ~42 lints
// across the crate; fixing them is not worth it on code due for replacement. Nuvio-owned
// crates (app, data, xtask) and the clean layer crates carry no such allow and stay strict.
// See docs/ARCHITECTURE.md (clippy-gate decision, 2026-12-20).
#![allow(clippy::all)]
#![allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[cfg(all(target_arch = "arm", target_os = "linux"))]
pub mod crash_capture;
pub mod keymanager;
pub mod port;
pub mod system;
pub mod webos;

pub use port::SERVICES;

#[cfg(test)]
mod sdl_pin_tests {
    /// **The SDL functions this crate declares are the four that stay, in the two files that hold them.**
    /// The stock SDL shell (the window, the GL context, the queue, the text-input panel) is `shell_sdl`'s;
    /// what is LG's is `system.rs`'s `SDL_GetWindowWMInfo` handshake (the television's SDL writes a larger
    /// `SDL_SysWMinfo` than the headers declare, so the buffer and the version query stay verbatim) with
    /// the `SDL_GL_GetAttribute` read of the surface it describes, and `webos.rs`'s `SDL_MinimizeWindow`
    /// for the Home key. A fifth declaration here is a second SDL seam beside the shell crate's. Reads
    /// the sources, because no host test can see a declaration.
    #[test]
    fn the_webos_crate_declares_exactly_the_sdl_functions_it_keeps() {
        fn walk(dir: &std::path::Path, src: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("read a source directory") {
                let path = entry.expect("a directory entry").path();
                if path.is_dir() {
                    walk(&path, src, found);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let rel = path
                        .strip_prefix(src)
                        .expect("under src")
                        .to_string_lossy()
                        .replace('\\', "/");
                    let text = std::fs::read_to_string(&path).expect("read a source file");
                    // Split with `concat!`, so this file's own text is never what it matches.
                    for piece in text.split(concat!("fn ", "SDL_")).skip(1) {
                        let name: String = piece
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .collect();
                        found.push(format!("{rel}: SDL_{name}"));
                    }
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        walk(&src, &src, &mut found);
        found.sort();
        assert_eq!(
            found,
            [
                "system.rs: SDL_GL_GetAttribute",
                "system.rs: SDL_GetVersion",
                "system.rs: SDL_GetWindowWMInfo",
                "webos.rs: SDL_MinimizeWindow",
            ],
            "an SDL function is declared outside the four this crate keeps"
        );
    }
}
