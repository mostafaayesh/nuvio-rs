//! Play history: every title played through the Detail -> stream addon -> player flow is recorded
//! locally (title, episode, facts, artwork, progress) and surfaced as the Home "Recently played"
//! row. Persisted atomically as `history.json` under the cache/data root; no URLs are stored.
//!
//! Series keep one progress entry per episode (`episodes`, keyed by Cinemeta episode id). The
//! legacy top-level fields mirror the most recently played episode for the Home card.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use nuvio_data::{MetaPreview, PosterShape};
use serde::{Deserialize, Serialize};

use crate::torbox_ui::{NowPlaying, TorBoxModel};

const MAX_ENTRIES: usize = 80;
const MAX_VISIBLE: usize = 12;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct EpisodeProgress {
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub finished: bool,
    #[serde(default)]
    pub watched_at: u64,
}

impl EpisodeProgress {
    pub fn percent(&self) -> f32 {
        match self.duration_ms {
            Some(dur) if dur > 0 => (self.position_ms as f32 / dur as f32).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }
}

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
    pub genres: Vec<String>,
    #[serde(default)]
    pub director: Vec<String>,
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub progress: f32,
    #[serde(default)]
    pub finished: bool,
    /// Per-episode progress, keyed by Cinemeta video id (e.g. `tt0903747:3:7`).
    #[serde(default)]
    pub episodes: BTreeMap<String, EpisodeProgress>,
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

fn update_entry_progress(entry: &mut HistoryEntry) {
    if let Some(dur) = entry.duration_ms.filter(|dur| *dur > 0) {
        entry.progress = (entry.position_ms as f32 / dur as f32).clamp(0.0, 1.0);
        entry.finished = entry.progress >= 0.95 || entry.position_ms >= dur - 10_000;
    }
}

/// Start (or continue) a history entry for the stream about to play. Starting playback never
/// clears an existing resume position; only `record_progress` moves it once the player reports
/// real progress. Returns the entry key, or `None` when the title has no Cinemeta id.
pub fn record_start(
    model: &TorBoxModel,
    info: &NowPlaying,
    stream: Option<&nuvio_data::Stream>,
) -> Option<String> {
    let meta = model.detail.meta.as_ref()?;
    if meta.id.trim().is_empty() {
        return None;
    }
    let is_series = model.detail.kind == "series" || meta.kind == "series";
    let episode = if is_series {
        model.detail.stream_title.clone()
    } else {
        None
    };
    let episode_key = if is_series {
        Some(
            model
                .detail
                .stream_video_id
                .clone()
                .filter(|id| !id.is_empty())
                .or_else(|| episode.clone())?,
        )
    } else {
        None
    };
    let year = meta
        .release_info
        .as_deref()
        .or(meta.released.as_deref())
        .map(|s| s.chars().take(4).collect::<String>())
        .filter(|s| !s.is_empty());
    let mut facts = if info.facts.is_empty() {
        stream
            .map(|s| crate::torbox_ui::stream_facts(s).summary())
            .unwrap_or_default()
    } else {
        info.facts.clone()
    };
    if is_series && facts.is_empty() {
        if let Some(label) = episode.as_deref() {
            facts = label.to_owned();
        }
    }
    let runtime_duration = parse_runtime(&meta.runtime);
    let incoming_duration = info.duration_ms.or(runtime_duration);
    let watched_at = now_secs();
    let key = meta.id.clone();

    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let existing = entries.iter_mut().find(|e| e.key == key);
    let entry = if let Some(entry) = existing {
        update_entry_meta(
            entry,
            meta,
            &episode,
            facts,
            is_series,
            incoming_duration,
            watched_at,
        );
        entry
    } else {
        let mut entry = HistoryEntry {
            key: key.clone(),
            kind: model.detail.kind.clone(),
            title: meta.name.clone(),
            episode: episode.clone(),
            facts,
            poster: meta.poster.clone(),
            background: meta.background.clone(),
            description: meta.description.clone(),
            year,
            runtime: meta.runtime.clone(),
            genres: meta.genres.clone(),
            director: meta.director.clone(),
            position_ms: 0,
            duration_ms: incoming_duration,
            progress: 0.0,
            finished: false,
            episodes: BTreeMap::new(),
            watched_at,
        };
        entry.duration_ms = incoming_duration;
        entries.insert(0, entry);
        &mut entries[0]
    };
    if let Some(ep_key) = episode_key.as_deref() {
        if let Some(ep) = entry.episodes.get(ep_key).cloned() {
            entry.position_ms = ep.position_ms;
            entry.duration_ms = ep.duration_ms.or(incoming_duration);
            entry.progress = ep.percent();
            entry.finished = ep.finished;
        } else {
            reset_for_new_episode(entry, incoming_duration);
        }
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.watched_at));
    entries.truncate(MAX_ENTRIES);
    save(entries);
    Some(key)
}

fn update_entry_meta(
    entry: &mut HistoryEntry,
    meta: &nuvio_data::Meta,
    episode: &Option<String>,
    facts: String,
    is_series: bool,
    incoming_duration: Option<i64>,
    watched_at: u64,
) {
    entry.episode = episode.clone();
    if !facts.is_empty() {
        entry.facts = facts;
    }
    entry.poster = meta.poster.clone();
    entry.background = meta.background.clone();
    entry.description = meta.description.clone();
    entry.runtime = meta.runtime.clone();
    if !meta.genres.is_empty() {
        entry.genres = meta.genres.clone();
    }
    if !meta.director.is_empty() {
        entry.director = meta.director.clone();
    }
    if let Some(dur) = incoming_duration {
        if !is_series {
            entry.duration_ms = Some(dur);
        }
    }
    entry.watched_at = watched_at;
}

/// A new episode starts clean: never inherit the previous episode's position/time left.
fn reset_for_new_episode(entry: &mut HistoryEntry, duration: Option<i64>) {
    entry.position_ms = 0;
    entry.duration_ms = duration;
    entry.progress = 0.0;
    entry.finished = false;
}

pub fn parse_runtime(text: &Option<String>) -> Option<i64> {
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

/// Record how far a playback session got, updating per-episode and top-level progress.
pub fn record_progress(
    key: &str,
    video_id: Option<&str>,
    label: Option<&str>,
    position_ms: Option<i64>,
    duration_ms: Option<i64>,
) {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let Some(entry) = entries.iter_mut().find(|e| e.key == key) else {
        return;
    };
    if let Some(dur) = duration_ms.filter(|dur| *dur > 0) {
        entry.duration_ms = Some(dur);
    }
    if entry.duration_ms.is_none() {
        entry.duration_ms = parse_runtime(&entry.runtime);
    }
    if let Some(pos) = position_ms {
        entry.position_ms = pos.max(0);
    }
    let is_series = entry.kind == "series" || video_id.is_some() || label.is_some();
    if let Some(label) = label {
        entry.episode = Some(label.to_owned());
    }
    if is_series {
        let ep_key = video_id
            .map(str::to_owned)
            .or_else(|| label.map(str::to_owned))
            .unwrap_or_default();
        if !ep_key.is_empty() {
            let mut ep = entry.episodes.get(&ep_key).cloned().unwrap_or_default();
            ep.position_ms = entry.position_ms;
            ep.duration_ms = entry.duration_ms.or(ep.duration_ms);
            ep.watched_at = now_secs();
            if let (Some(dur), _) = (ep.duration_ms, ep.position_ms) {
                if dur > 0 {
                    let progress = (ep.position_ms as f32 / dur as f32).clamp(0.0, 1.0);
                    ep.finished = progress >= 0.95 || ep.position_ms >= dur - 10_000;
                }
            }
            entry.episodes.insert(ep_key, ep);
        }
    }
    update_entry_progress(entry);
    if let Some(ep_key) = video_id.or(label) {
        let snapshot = entry.clone();
        if let Some(ep) = snapshot.episodes.get(ep_key) {
            entry.progress = ep.percent();
            entry.finished = ep.finished;
            if entry.duration_ms.is_none() {
                entry.duration_ms = ep.duration_ms;
            }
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

fn entry_resume_position(position: i64, progress: f32, finished: bool) -> Option<i64> {
    if finished || progress < 0.01 || position < 15_000 {
        return None;
    }
    Some(position)
}

/// Previously saved position worth resuming for the same title/episode.
/// For series pass the episode id and/or label; for films both are `None`.
/// Progress (0..1) of a part-watched film, for the Library poster progress bar.
pub fn film_progress(key: &str) -> Option<f32> {
    let entries = recent_entries();
    let entry = entries.iter().find(|entry| entry.key == key)?;
    if entry.finished || entry.kind == "series" || entry.progress <= 0.01 {
        return None;
    }
    Some(entry.progress.clamp(0.0, 1.0))
}

pub fn resume_for(key: &str, video_id: Option<&str>, label: Option<&str>) -> Option<i64> {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let entry = entries.iter().find(|e| e.key == key)?;
    if let Some(video_id) = video_id {
        if let Some(ep) = entry.episodes.get(video_id) {
            let progress = ep.percent();
            return entry_resume_position(ep.position_ms, progress, ep.finished);
        }
    }
    if (label.is_some() || video_id.is_some()) && entry.episode.as_deref() != label {
        return None;
    }
    entry_resume_position(entry.position_ms, entry.progress, entry.finished)
}

/// Progress for one episode of a series (keyed by Cinemeta video id).
pub fn episode_progress(key: &str, video_id: &str) -> Option<EpisodeProgress> {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let entry = entries.iter().find(|e| e.key == key)?;
    entry.episodes.get(video_id).cloned()
}

/// Most recently watched unfinished episode of a series (video id, label).
pub fn latest_unfinished(key: &str) -> Option<(String, Option<String>)> {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let entry = entries.iter().find(|e| e.key == key)?;
    let (id, _) = entry
        .episodes
        .iter()
        .filter(|(_, ep)| !ep.finished && ep.position_ms >= 15_000)
        .max_by_key(|(_, ep)| ep.watched_at)?;
    Some((id.clone(), entry.episode.clone()))
}

/// The most recently watched episode id of a series, finished or not.
pub fn latest_episode(key: &str) -> Option<String> {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let entry = entries.iter().find(|e| e.key == key)?;
    entry
        .episodes
        .iter()
        .max_by_key(|(_, ep)| ep.watched_at)
        .map(|(id, _)| id.clone())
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
            genres: Vec::new(),
            director: Vec::new(),
            position_ms: 60_000,
            duration_ms: Some(155 * 60_000),
            progress: 0.006,
            finished: false,
            episodes: BTreeMap::new(),
            watched_at: 42,
        };
        let json = serde_json::to_string(&entry).unwrap();
        let back: HistoryEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back.key, entry.key);
        assert_eq!(back.position_ms, 60_000);
    }

    #[test]
    fn episode_progress_serialises_and_reports_percent() {
        let ep = EpisodeProgress {
            position_ms: 30_000,
            duration_ms: Some(60_000),
            finished: false,
            watched_at: 5,
        };
        assert!((ep.percent() - 0.5).abs() < 1e-6);
        let back: EpisodeProgress =
            serde_json::from_str(&serde_json::to_string(&ep).unwrap()).unwrap();
        assert_eq!(back, ep);
    }
}
