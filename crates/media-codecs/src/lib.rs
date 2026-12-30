//! Bundled FFmpeg codec ABI and jobs. The physical feed uses `play_feed` and
//! `net`; player policy stays in `plx_media`.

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

pub mod ffi;
#[cfg(any(test, feature = "test-support"))]
pub mod host_test_support;
pub mod mp3_pcm;
pub mod pcm;
pub mod speed_audio;
mod speed_decoder;
pub mod subtitle;
pub mod subtitle_extract;
mod venc;
pub use speed_decoder::SpeedDecoder;
pub use venc::Venc;
