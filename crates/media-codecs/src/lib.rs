//! Bundled FFmpeg codec ABI and jobs. The physical feed uses `play_feed` and
//! `net`; player policy stays in `plx_media`.

// Inherited FFmpeg ABI bindings: every `pub unsafe fn` here wraps a C codec call whose contract
// lives in the C header. clippy 1.100 denies `missing_safety_doc` by default; writing sixteen
// safety sections for un-analyzed C contracts would be guesswork. Documented as these become
// Nuvio-owned code.
#![allow(clippy::missing_safety_doc)]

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
