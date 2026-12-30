//! os: what this television is and keeps, for the PlxNative application core.
//!
//! The storage helper's client and its wire protocol (`storage`), the codec table (`devcaps`), the
//! artwork cache (`imgcache`), the localization catalog (`i18n`), the Cloud Lab session file
//! (`labcfg`) and the interfaces the webOS port fills at boot (`tv`). It is the `os` layer of
//! `ci/module-layers.ini`: it uses `base` and `machine` and nothing else. The webOS identity
//! (`webos`) and the LS2 key stores (`keymanager`) are not here: they are the webOS platform
//! crate's (`plx_platform_webos`, W7b of `docs/platform-ports.md`), which fills `tv` at boot.
//!
//! The crate owns its build script: it generates the `i18n::msg` catalog and the `Preference`/`Language` enums from `locales/` and
//! `locales/languages.json`, and the
//! install-identity `Flavor` enum `storage::state` includes (the storage helper includes the same
//! file, through the same generator). The application's version string is NOT known here; the
//! application hands it to `storage::diagnostics::start`.
//!
//! `test-support` exposes the `cfg(test)` seams other layers' tests build on (`i18n`'s thread
//! locale, `storage`'s commit-failure and unlink-fault injection and the in-process helper backend,
//! `tv`'s sandbox, home and secure-store seams) and keeps this crate's test-mode behaviour (the
//! English default locale, the absent-port fallback, the commit-failure hook) when a dependent's
//! tests build it. The application crate enables it in `[dev-dependencies]` only, so no shipped
//! build sees it.

// nuvio_os is full of c_long<->i64 width boundaries: TV-plane task ids (the sink mailbox,
// PlaneUnload/PlaneFinish), seat handle ids, and mktime's time_t. A conversion that is the identity
// on x86_64 (c_long = i64) is a widening on armv7 (c_long = i32), and is what keeps the i64-typed
// plane/event API target-independent. clippy --fix on x86_64 stripped them; they are restored here
// and the identity-conversion lint is allowed crate-wide rather than per site.
#![allow(clippy::useless_conversion)]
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

pub mod devcaps; // what this SoC decodes — the TV's own codec table, read once at boot (the capability profile + direct-play gate derive from it)
pub mod i18n;
pub mod imgcache; // bounded persistent artwork cache shared by every image source
pub mod labcfg;
pub mod playback_trace; // `lab.json` (the Cloud Lab session config) and the two answers `ui/` and `screens/` ask of it: is this key the trigger, is the menu row on
                        // Stage A foundation: owner adapters connect these APIs in the next integration stage.
#[allow(dead_code)]
pub mod storage;
pub mod tv; // the television as everything outside the platform crate sees it: the interfaces the webOS port fills at boot (step L15)
