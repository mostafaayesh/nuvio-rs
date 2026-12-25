//! Play history: every title played through the Detail -> stream addon -> player flow is recorded
//! locally (title, episode, facts, artwork, progress) and surfaced as the Home "Recently played"
//! row. Persisted atomically as `history.json` under the cache/data root; no URLs are stored.

use std::collections::HashMap;
use std::fs;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use nuvio_data::{MetaPreview, PosterShape};
use serde::{Deserialize, Serialize};

use crate::torbox_ui::{NowPlaying, TorBoxModel};

const MAX_ENTRIES: usize = 80;
const MAX_VISIBLE: usize = 12;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Content identity: the Cinemeta meta id (one card per title/show).
    pub key: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub episode: Option<String>,
    #[serde(default)]
    pub facts: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub progress: f32,
    #[serde(default)]
    pub finished: bool,
    pub watched_at: u64,
}

static STORE: OnceLock<Mutex<Option<Vec<HistoryEntry>>>> = OnceLock::new();

fn store() -> &'static Mutex<Option<Vec<HistoryEntry>>> {
    STORE.get_or_init(|| Mutex::new(None))
}

fn history_path() -> Option<std::path::PathBuf> {
    Some(crate::cache::data_root()?.join("history.json"))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_locked(guard: &mut Option<Vec<HistoryEntry>>) -> &mut Vec<HistoryEntry> {
    if guard.is_none() {
        let entries = history_path()
            .and_then(|path| fs::read(&path).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<HistoryEntry>>(&bytes).ok())
            .unwrap_or_default();
        *guard = Some(entries);
    }
    guard.as_mut().expect("history loaded")
}

fn save(entries: &[HistoryEntry]) {
    let Some(path) = history_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let Ok(bytes) = serde_json::to_vec(entries) else {
        return;
    };
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    if fs::write(&tmp, bytes).is_ok() {
        if fs::rename(&tmp, &path).is_err() {
            // Windows rename over an existing file can fail; fall back to a direct write.
            let _ = fs::remove_file(&path);
            let _ = fs::rename(&tmp, &path);
        }
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

/// Start (or restart) a history entry for the stream about to play. Returns the entry key, or
/// `None` when the title has no Cinemeta id (TorBox-only library items are not listed here).
pub fn record_start(
    model: &TorBoxModel,
    info: &NowPlaying,
    stream: Option<&nuvio_data::Stream>,
) -> Option<String> {
    let meta = model.detail.meta.as_ref()?;
    if meta.id.trim().is_empty() {
        return None;
    }
    let is_series = model.detail.kind == "series";
    let episode = if is_series {
        model.detail.stream_title.clone()
    } else {
        None
    };
    let year = meta
        .release_info
        .as_deref()
        .or(meta.released.as_deref())
        .map(|s| s.chars().take(4).collect::<String>())
        .filter(|s| !s.is_empty());
    let facts = if info.facts.is_empty() {
        stream
            .map(|s| {
                let f = crate::torbox_ui::stream_facts(s);
                f.summary()
            })
            .unwrap_or_default()
    } else {
        info.facts.clone()
    };
    let mut entry = HistoryEntry {
        key: meta.id.clone(),
        kind: model.detail.kind.clone(),
        title: meta.name.clone(),
        episode,
        facts,
        poster: meta.poster.clone(),
        background: meta.background.clone(),
        description: meta.description.clone(),
        year,
        runtime: meta.runtime.clone(),
        position_ms: 0,
        duration_ms: info.duration_ms,
        progress: 0.0,
        finished: false,
        watched_at: now_secs(),
    };
    if entry.duration_ms.is_none() {
        entry.duration_ms = parse_runtime(&entry.runtime);
    }
    let watched_at = entry.watched_at;
    let key = entry.key.clone();
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    if let Some(existing) = entries.iter_mut().find(|e| e.key == entry.key) {
        // Replaying the same title resets progress but keeps the freshly captured metadata.
        existing.episode = entry.episode;
        existing.facts = entry.facts;
        existing.poster = entry.poster;
        existing.background = entry.background;
        existing.description = entry.description;
        existing.runtime = entry.runtime;
        existing.duration_ms = entry.duration_ms;
        existing.position_ms = 0;
        existing.progress = 0.0;
        existing.finished = false;
        existing.watched_at = watched_at;
    } else {
        entries.insert(0, entry);
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.watched_at));
    entries.truncate(MAX_ENTRIES);
    save(entries);
    Some(key)
}

fn parse_runtime(text: &Option<String>) -> Option<i64> {
    let text = text.as_deref()?.to_ascii_lowercase();
    let mut minutes = 0i64;
    let mut pending = 0i64;
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            pending = pending * 10 + ch.to_digit(10).unwrap_or(0) as i64;
        } else if ch == 'h' {
            minutes += pending * 60;
            pending = 0;
        } else if ch == 'm' {
            minutes += pending;
            pending = 0;
        }
    }
    if pending > 0 && minutes == 0 {
        minutes = pending;
    }
    (minutes > 0).then_some(minutes * 60_000)
}

/// Record how far a playback session got, updating progress/finished and persistence.
pub fn record_progress(key: &str, position_ms: Option<i64>) {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let Some(entry) = entries.iter_mut().find(|e| e.key == key) else {
        return;
    };
    if let Some(pos) = position_ms {
        entry.position_ms = pos.max(0);
    }
    if let (Some(dur), _pos) = (entry.duration_ms, entry.position_ms) {
        if dur > 0 {
            entry.progress = (entry.position_ms as f32 / dur as f32).clamp(0.0, 1.0);
            entry.finished = entry.progress >= 0.95 || entry.position_ms >= dur - 10_000;
        }
    }
    entry.watched_at = now_secs();
    entries.sort_by_key(|a| std::cmp::Reverse(a.watched_at));
    save(entries);
}

/// Recently played entries, newest first (cloned).
pub fn recent_entries() -> Vec<HistoryEntry> {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    load_locked(&mut guard).clone()
}

/// Recent history converted to Home cards (`MetaPreview`).
pub fn recent_previews() -> Vec<MetaPreview> {
    recent_entries()
        .into_iter()
        .filter(|entry| !entry.key.is_empty())
        .take(MAX_VISIBLE)
        .map(|entry| MetaPreview {
            id: entry.key.clone(),
            kind: entry.kind.clone(),
            name: entry.title.clone(),
            poster: entry.poster.clone(),
            poster_shape: PosterShape::Poster,
            background: entry.background.clone(),
            logo: None,
            description: entry.description.clone(),
            release_info: entry.year.clone(),
            released: None,
            imdb_rating: None,
            genres: Vec::new(),
            runtime: entry.runtime.clone(),
        })
        .collect()
}

/// Human line for a history card (e.g. "S1 E2 · Resume 42%" or "Finished").
pub fn progress_label(entries: &[HistoryEntry], key: &str) -> Option<String> {
    let entry = entries.iter().find(|e| e.key == key)?;
    let mut parts = Vec::new();
    if let Some(episode) = &entry.episode {
        parts.push(episode.clone());
    }
    if entry.finished {
        parts.push("Finished".into());
    } else if entry.progress > 0.01 {
        parts.push(format!(
            "Resume {}%",
            (entry.progress * 100.0).round() as u32
        ));
    }
    if !entry.facts.is_empty() {
        parts.push(entry.facts.clone());
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Previously saved position worth resuming, when the same title/episode was left unfinished.
pub fn resume_for(key: &str, episode: Option<&str>) -> Option<i64> {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let entry = entries.iter().find(|e| e.key == key)?;
    if entry.episode.as_deref() != episode {
        return None;
    }
    if entry.finished || entry.progress < 0.01 || entry.position_ms < 15_000 {
        return None;
    }
    Some(entry.position_ms)
}

/// Clear all history (Settings -> Clear play history).
pub fn clear() {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    *guard = Some(Vec::new());
    save(&[]);
}

/// Format seconds of watch time compactly ("42m").
#[allow(dead_code)]
pub fn summary_line(entries: &[HistoryEntry]) -> String {
    let total: i64 = entries.iter().map(|e| e.position_ms).sum();
    let mins = total / 60_000;
    let mut by_key: HashMap<&str, usize> = HashMap::new();
    for entry in entries {
        *by_key.entry(entry.kind.as_str()).or_default() += 1;
    }
    format!("{} titles · {}m watched", entries.len(), mins)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_parser_reads_cinemeta_strings() {
        assert_eq!(parse_runtime(&Some("142 min".into())), Some(142 * 60_000));
        assert_eq!(parse_runtime(&Some("2h 47m".into())), Some(167 * 60_000));
        assert_eq!(parse_runtime(&Some("".into())), None);
    }

    #[test]
    fn entry_serialises_round_trip() {
        let entry = HistoryEntry {
            key: "tt1".into(),
            kind: "movie".into(),
            title: "Dune".into(),
            episode: None,
            facts: "2021 · 4K".into(),
            poster: None,
            background: None,
            description: None,
            year: Some("2021".into()),
            runtime: Some("155 min".into()),
            position_ms: 60_000,
            duration_ms: Some(155 * 60_000),
            progress: 0.006,
            finished: false,
            watched_at: 42,
        };
        let json = serde_json::to_string(&entry).unwrap();
        let back: HistoryEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back.key, entry.key);
        assert_eq!(back.position_ms, 60_000);
    }
}
