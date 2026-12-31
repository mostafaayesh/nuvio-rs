//! Small persisted app preferences (`settings.json` under the cache/data root).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::motion::MotionMode;

const BIT_REDUCED: u8 = 1;
const BIT_SKIP_PROMPTS: u8 = 2;
const BIT_PLAY_NEXT: u8 = 4;
const BIT_KEEP_PLAY: u8 = 8;

fn default_true() -> bool {
    true
}

/// Subtitle language choices for automatic selection. Empty means off.
pub const SUBTITLE_LANGUAGES: &[&str] = &[
    "English",
    "Arabic",
    "Spanish",
    "French",
    "German",
    "Italian",
    "Portuguese",
    "Russian",
    "Japanese",
    "Korean",
    "Chinese",
    "Hindi",
    "Turkish",
    "Dutch",
    "Polish",
    "Swedish",
    "Hebrew",
    "Thai",
    "Vietnamese",
    "Indonesian",
    "Czech",
    "Hungarian",
    "Romanian",
    "Ukrainian",
    "Persian",
    "Urdu",
    "Bengali",
    "Tamil",
    "Telugu",
    "Greek",
    "Finnish",
    "Danish",
    "Norwegian",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Prefs {
    #[serde(default)]
    motion_mode: MotionMode,
    #[serde(default = "default_true")]
    skip_prompts: bool,
    #[serde(default = "default_true")]
    play_next: bool,
    #[serde(default)]
    keep_watching_play: bool,
    #[serde(default)]
    subtitle_language: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            motion_mode: MotionMode::Full,
            skip_prompts: true,
            play_next: true,
            keep_watching_play: false,
            subtitle_language: String::new(),
        }
    }
}

/// Bits: 1 = Reduced motion, 2 = skip prompts, 4 = play next episode. Defaults: prompts on.
static FLAGS: AtomicU8 = AtomicU8::new(BIT_SKIP_PROMPTS | BIT_PLAY_NEXT);
static SUBTITLE_LANGUAGE: Mutex<String> = Mutex::new(String::new());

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
    if prefs.keep_watching_play {
        flags |= BIT_KEEP_PLAY;
    }
    FLAGS.store(flags, Ordering::Relaxed);
    if let Ok(mut lang) = SUBTITLE_LANGUAGE.lock() {
        *lang = prefs.subtitle_language.clone();
    }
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
        keep_watching_play: flags & BIT_KEEP_PLAY != 0,
        subtitle_language: SUBTITLE_LANGUAGE
            .lock()
            .map(|l| l.clone())
            .unwrap_or_default(),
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

/// Whether OK on a Keep-watching card starts playback immediately (default: opens the title).
pub fn keep_watching_play() -> bool {
    current().keep_watching_play
}

pub fn toggle_keep_watching_play() -> bool {
    let next = !keep_watching_play();
    update(|prefs| prefs.keep_watching_play = next);
    next
}

/// Selected automatic subtitle language, or empty when off.
pub fn subtitle_language() -> String {
    current().subtitle_language
}

/// Cycle Off -> English -> Arabic -> ... and persist the choice.
pub fn cycle_subtitle_language() -> String {
    let current = subtitle_language();
    let next = if current.is_empty() {
        SUBTITLE_LANGUAGES[0].to_string()
    } else {
        match SUBTITLE_LANGUAGES.iter().position(|l| *l == current) {
            Some(i) if i + 1 < SUBTITLE_LANGUAGES.len() => SUBTITLE_LANGUAGES[i + 1].to_string(),
            _ => String::new(),
        }
    };
    let chosen = next.clone();
    update(|prefs| prefs.subtitle_language = next);
    chosen
}

/// Normalize a language code or display name to its display name (empty when unknown).
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
fn canonical_language(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let base = lower.split(['-', '_']).next().unwrap_or(&lower);
    let name = match base {
        "eng" | "en" | "english" => "English",
        "spa" | "es" | "spanish" => "Spanish",
        "fre" | "fra" | "fr" | "french" => "French",
        "ger" | "deu" | "de" | "german" => "German",
        "ita" | "it" | "italian" => "Italian",
        "por" | "pt" | "portuguese" => "Portuguese",
        "rus" | "ru" | "russian" => "Russian",
        "jpn" | "ja" | "japanese" => "Japanese",
        "kor" | "ko" | "korean" => "Korean",
        "chi" | "zho" | "zh" | "chinese" => "Chinese",
        "ara" | "ar" | "arabic" => "Arabic",
        "hin" | "hi" | "hindi" => "Hindi",
        "tur" | "tr" | "turkish" => "Turkish",
        "dut" | "nld" | "nl" | "dutch" => "Dutch",
        "pol" | "pl" | "polish" => "Polish",
        "swe" | "sv" | "swedish" => "Swedish",
        "nor" | "no" | "norwegian" => "Norwegian",
        "dan" | "da" | "danish" => "Danish",
        "fin" | "fi" | "finnish" => "Finnish",
        "gre" | "ell" | "el" | "greek" => "Greek",
        "heb" | "he" | "hebrew" => "Hebrew",
        "tha" | "th" | "thai" => "Thai",
        "vie" | "vi" | "vietnamese" => "Vietnamese",
        "ind" | "id" | "indonesian" => "Indonesian",
        "ces" | "cze" | "cs" | "czech" => "Czech",
        "hun" | "hu" | "hungarian" => "Hungarian",
        "ron" | "rum" | "ro" | "romanian" => "Romanian",
        "ukr" | "uk" | "ukrainian" => "Ukrainian",
        "fas" | "per" | "fa" | "persian" => "Persian",
        "urd" | "ur" | "urdu" => "Urdu",
        "ben" | "bn" | "bengali" => "Bengali",
        "tam" | "ta" | "tamil" => "Tamil",
        "tel" | "te" | "telugu" => "Telugu",
        _ => "",
    };
    if !name.is_empty() {
        name.to_string()
    } else if trimmed.eq_ignore_ascii_case("English") {
        "English".to_string()
    } else {
        String::new()
    }
}

/// True when a track's language code/name (or title text) matches the selected language.
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub fn language_matches(track: Option<&str>, wanted: &str) -> bool {
    let Some(text) = track.map(str::trim).filter(|t| !t.is_empty()) else {
        return false;
    };
    if text.eq_ignore_ascii_case(wanted) {
        return true;
    }
    let track_name = canonical_language(text);
    let wanted_name = canonical_language(wanted);
    if !wanted_name.is_empty() && track_name.eq_ignore_ascii_case(&wanted_name) {
        return true;
    }
    // Unlabelled language fields sometimes carry the name inside the title ("English SDH").
    let lower = text.to_ascii_lowercase();
    let padded = format!(" {lower} ");
    let mut needles: Vec<String> = Vec::new();
    for w in [wanted, wanted_name.as_str()] {
        let w = w.trim().to_ascii_lowercase();
        if !w.is_empty() {
            needles.push(w);
        }
    }
    needles
        .iter()
        .any(|w| lower.starts_with(w) || lower.ends_with(w) || padded.contains(&format!(" {w} ")))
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
        assert!(prefs.subtitle_language.is_empty());
    }

    #[test]
    fn prefs_round_trip_all_fields() {
        let prefs = Prefs {
            motion_mode: MotionMode::Reduced,
            skip_prompts: false,
            play_next: false,
            keep_watching_play: true,
            subtitle_language: "Arabic".into(),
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
        assert!(prefs.subtitle_language.is_empty());
    }

    #[test]
    fn language_matching_handles_codes_and_names() {
        assert!(language_matches(Some("eng"), "English"));
        assert!(language_matches(Some("en-US"), "English"));
        assert!(language_matches(Some("English SDH"), "English"));
        assert!(language_matches(Some("ara"), "Arabic"));
        assert!(!language_matches(Some("fre"), "English"));
        assert!(!language_matches(None, "English"));
    }
}
