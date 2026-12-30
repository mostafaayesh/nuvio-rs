//! Small persisted app preferences (`settings.json` under the cache/data root).
//! M0 carries only the motion mode; other preferences can join the same struct later.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::motion::MotionMode;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
struct Prefs {
    #[serde(default)]
    motion_mode: MotionMode,
}

static MOTION: AtomicU8 = AtomicU8::new(0);

fn path() -> Option<PathBuf> {
    Some(crate::cache::data_root()?.join("settings.json"))
}

fn parse(bytes: &[u8]) -> Prefs {
    serde_json::from_slice(bytes).unwrap_or_default()
}

fn encode(prefs: &Prefs) -> Option<Vec<u8>> {
    serde_json::to_vec_pretty(prefs).ok()
}

/// Load persisted preferences at boot. Missing/corrupt files fall back to defaults (Full).
pub fn load() {
    let prefs = path()
        .and_then(|path| fs::read(path).ok())
        .map(|bytes| parse(&bytes))
        .unwrap_or_default();
    store_mode(prefs.motion_mode);
}

pub fn motion_mode() -> MotionMode {
    if MOTION.load(Ordering::Relaxed) == 1 {
        MotionMode::Reduced
    } else {
        MotionMode::Full
    }
}

pub fn set_motion_mode(mode: MotionMode) {
    store_mode(mode);
    let prefs = Prefs { motion_mode: mode };
    let Some(path) = path() else {
        return;
    };
    let Some(bytes) = encode(&prefs) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    if fs::write(&tmp, bytes).is_ok() {
        if fs::rename(&tmp, &path).is_err() {
            // Windows rename over an existing file can fail; fall back to replace.
            let _ = fs::remove_file(&path);
            let _ = fs::rename(&tmp, &path);
        }
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

pub fn toggle_motion_mode() -> MotionMode {
    let next = match motion_mode() {
        MotionMode::Full => MotionMode::Reduced,
        MotionMode::Reduced => MotionMode::Full,
    };
    set_motion_mode(next);
    next
}

fn store_mode(mode: MotionMode) {
    let value = u8::from(mode == MotionMode::Reduced);
    MOTION.store(value, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_default_to_full_and_round_trip_reduced() {
        assert_eq!(parse(b"").motion_mode, MotionMode::Full);
        let bytes = encode(&Prefs {
            motion_mode: MotionMode::Reduced,
        })
        .expect("encode prefs");
        assert_eq!(parse(&bytes).motion_mode, MotionMode::Reduced);
        assert!(String::from_utf8(bytes).expect("utf8").contains("reduced"));
    }
}
