//! URI media protocol, ownership and diagnostic playback driver.
//!
//! The caller owns the route attempt and provides a sink, transport, clock-facing
//! main-thread token, and log function. No Plex route or buffer-feed engine is
//! referenced from this crate.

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
pub mod acb_bind;
pub mod acb_drive;
mod acb_envelope;
pub mod backend;
#[cfg(feature = "devtriggers")]
mod event_text;
pub mod picture_gate;
pub mod register_ladder;
mod session_io;
pub mod uri_lifecycle;
pub mod uri_protocol;
#[cfg(feature = "devtriggers")]
mod uri_trace;
#[cfg(feature = "devtriggers")]
pub mod uriprobe;
#[cfg(feature = "devtriggers")]
pub mod uriprobe_drive;
