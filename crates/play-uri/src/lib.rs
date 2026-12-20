//! URI media protocol, ownership and diagnostic playback driver.
//!
//! The caller owns the route attempt and provides a sink, transport, clock-facing
//! main-thread token, and log function. No Plex route or buffer-feed engine is
//! referenced from this crate.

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
