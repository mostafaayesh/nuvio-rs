//! Small persisted app preferences (`settings.json` under the cache/data root).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::motion::MotionMode;

const BIT_REDUCED: u8 = 1;
const BIT_SKIP_PROMPTS: u8 = 2;
const BIT_PLAY_NEXT: u8 = 4;

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Prefs {
    #[serde(default)]
    motion_mode: MotionMode,
    #[serde(default = "default_true")]
    skip_prompts: bool,
    #[serde(default = "default_true")]
    play_next: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            motion_mode: MotionMode::Full,
            skip_prompts: true,
            play_next: true,
        }
    }
}

/// Bits: 1 = Reduced motion, 2 = skip prompts, 4 = play next episode. Defaults: prompts on.
static FLAGS: AtomicU8 = AtomicU8::new(BIT_SKIP_PROMPTS | BIT_PLAY_NEXT);

fn path() -> Option<PathBuf> {
    Some(crate::cache::data_root()?.join("settings.json"))
}

fn parse(bytes: &[u8]) -> Prefs {
    serde_json::from_slice(bytes).unwrap_or_default()
}

fn encode(prefs: &Prefs) -> Option<Vec<u8>> {
    serde_json::to_vec_pretty(prefs).ok()
}

fn store(prefs: &Prefs) {
    let mut flags = 0;
    if prefs.motion_mode == MotionMode::Reduced {
        flags |= BIT_REDUCED;
    }
    if prefs.skip_prompts {
        flags |= BIT_SKIP_PROMPTS;
    }
    if prefs.play_next {
        flags |= BIT_PLAY_NEXT;
    }
    FLAGS.store(flags, Ordering::Relaxed);
}

fn current() -> Prefs {
    let mut flags = FLAGS.load(Ordering::Relaxed);
    if flags == 0 {
        flags = BIT_SKIP_PROMPTS | BIT_PLAY_NEXT;
    }
    Prefs {
        motion_mode: if flags & BIT_REDUCED != 0 {
            MotionMode::Reduced
        } else {
            MotionMode::Full
        },
        skip_prompts: flags & BIT_SKIP_PROMPTS != 0,
        play_next: flags & BIT_PLAY_NEXT != 0,
    }
}

fn save(prefs: &Prefs) {
    store(prefs);
    let Some(path) = path() else {
        return;
    };
    let Some(bytes) = encode(prefs) else {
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

/// Load persisted preferences at boot. Missing/corrupt files fall back to defaults.
pub fn load() {
    let prefs = path()
        .and_then(|path| fs::read(path).ok())
        .map(|bytes| parse(&bytes))
        .unwrap_or_default();
    store(&prefs);
}

pub fn motion_mode() -> MotionMode {
    current().motion_mode
}

/// Persist a changed preference while preserving the other fields on disk.
fn update(change: impl FnOnce(&mut Prefs)) {
    let mut prefs = path()
        .and_then(|path| fs::read(path).ok())
        .map(|bytes| parse(&bytes))
        .unwrap_or_else(current);
    change(&mut prefs);
    save(&prefs);
}

pub fn set_motion_mode(mode: MotionMode) {
    update(|prefs| prefs.motion_mode = mode);
}

pub fn toggle_motion_mode() -> MotionMode {
    let next = match motion_mode() {
        MotionMode::Full => MotionMode::Reduced,
        MotionMode::Reduced => MotionMode::Full,
    };
    set_motion_mode(next);
    next
}

pub fn skip_prompts() -> bool {
    current().skip_prompts
}

pub fn toggle_skip_prompts() -> bool {
    let next = !skip_prompts();
    update(|prefs| prefs.skip_prompts = next);
    next
}

pub fn play_next() -> bool {
    current().play_next
}

pub fn toggle_play_next() -> bool {
    let next = !play_next();
    update(|prefs| prefs.play_next = next);
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_keep_prompts_and_play_next_on() {
        let prefs = parse(b"");
        assert_eq!(prefs.motion_mode, MotionMode::Full);
        assert!(prefs.skip_prompts);
        assert!(prefs.play_next);
    }

    #[test]
    fn prefs_round_trip_all_fields() {
        let prefs = Prefs {
            motion_mode: MotionMode::Reduced,
            skip_prompts: false,
            play_next: false,
        };
        let bytes = encode(&prefs).expect("encode prefs");
        assert_eq!(parse(&bytes), prefs);
        assert!(String::from_utf8(bytes).expect("utf8").contains("reduced"));
    }

    #[test]
    fn old_settings_without_new_fields_keep_defaults() {
        let prefs = parse(br#"{"motion_mode":"reduced"}"#);
        assert_eq!(prefs.motion_mode, MotionMode::Reduced);
        assert!(prefs.skip_prompts);
        assert!(prefs.play_next);
    }
}
