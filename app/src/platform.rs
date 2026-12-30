//! Platform identity and storage locations.
//!
//! Keep webOS-specific paths and ids here instead of scattering them through screens and caches.
//! A new TV target (Tizen, another Linux shell) supplies its own values in this module; the rest
//! of the app asks for candidates and never names an install directory.

use std::path::PathBuf;

/// The app id used when the launcher does not hand one over (`APPID`).
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub const APP_ID: &str = "space.nuviors.webos";

/// Default data/cache locations, in priority order. `NUVIO_CACHE_DIR` is checked by the cache
/// layer before asking this list.
pub fn cache_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/media/developer/space.nuviors.webos-cache"),
        nuvio_base::paths::runtime_dir().join("cache"),
    ]
}

/// Default `stream.url` locations on the TV, in priority order. Environment overrides and the
/// `$HOME`/cwd developer fallbacks are handled by the addon config loader.
pub fn stream_addon_files() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/media/developer/space.nuviors.webos-stream.url"),
        PathBuf::from("/media/developer/space.nuviors.webos/stream.url"),
    ]
}

/// TV-specific TorBox key-file locations for an app id.
pub fn torbox_key_files(id: &str) -> Vec<PathBuf> {
    vec![
        PathBuf::from(format!("/media/developer/{id}-torbox.key")),
        PathBuf::from(format!("/media/internal/.{id}-torbox.key")),
    ]
}
