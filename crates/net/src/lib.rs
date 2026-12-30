//! net: the application core's HTTP and byte-stream transports, and `ws`, the sans-IO RFC 6455
//! codec and the WebSocket transport that runs it over libcurl's `CONNECT_ONLY` socket
//! (`net::connect_only`).
//!
//! `net` is the blocking HTTPS client over the television's own libcurl (bound at run time by a
//! SONAME candidate list through `nuvio_base::dynlib!`, so nothing is linked here), `curlio`
//! is the interruptible HTTPS byte-range source, and `stream` is the plaintext socket stream. It is the `net` layer of `ci/module-layers.ini`: it uses `base`
//! (and `os`, which it does not name today) and nothing else.
//!
//! `test-support` exposes the loopback PMS fixtures (`net::mint_cert`, `spawn_dual_protocol`, ...),
//! the `keypin` and `resolve` test seams and the canned-response helpers that the layers above
//! build their tests on, plus the one test-only CA-bundle override `net::request_result` honours.
//! The application crate enables it in `[dev-dependencies]` only, so no shipped build sees it.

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

pub mod net; // HTTPS client over the TV's libcurl (plex.tv account/login calls — stream.rs can't do TLS/DNS)
#[path = "curlio.rs"]
pub mod range_io; // interruptible HTTPS byte-range source
pub mod stream;
pub mod ws;
