//! Host link configuration for the ui layer's own test binary, and nothing else.
//!
//! `ui` draws through `gfx`, which declares the GLES2, EGL and SDL2_ttf symbols its drawing code
//! calls. This crate's `--test` binary is a real executable that reaches them (the widget tests
//! rasterize icons and measure text). The lines are the same ones, from the same file
//! (`../build_support/host_link.rs`), so the crates cannot disagree.
//!
//! On the television `host_link::emit` prints nothing (`target_arch = "arm"`); the application
//! crate's build script supplies the NDK library set. No environment variable is read except
//! cargo's own target description, so an ordinary rebuild never re-runs it.

#[path = "../build_support/host_link.rs"]
mod host_link;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../build_support/host_link.rs");
    host_link::emit();
}
