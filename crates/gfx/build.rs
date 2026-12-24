//! Host link configuration for the gfx layer's own test binary, and nothing else.
//!
//! `gfx` declares the GLES2, EGL and SDL2_ttf symbols its drawing code calls. Its `--test` binary
//! is a real executable that reaches them (the drawing tests make `gfx` and `text` live), so on the
//! host it needs the same SDL and GL libraries the application crate's build script supplies to the
//! application's binaries. The lines are the same ones, from the same file
//! (`../build_support/host_link.rs`), so the two cannot disagree.
//!
//! On the television this script prints no `rustc-link-*` line at all: `host_link::emit` returns
//! for `target_arch = "arm"`. No environment variable is read except cargo's own target
//! description, so an ordinary rebuild never re-runs it.

#[path = "../build_support/host_link.rs"]
mod host_link;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../build_support/host_link.rs");
    host_link::emit();
}
