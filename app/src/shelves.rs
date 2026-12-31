//! Home shelf recipes: plain functions from history, saved titles and catalog answers to the list
//! of shelves Home shows. Every rule here is testable without a screen or a network.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use nuvio_data::{MetaPreview, PosterShape};

use crate::history::HistoryEntry;
use crate::library::SavedTitle;

const MAX_SHELVES: usize = 6;
const SHELF_LEN: usize = 12;
const WATCHING_DAYS: u64 = 90;
const RECENT_DAYS: u64 = 90;
const TASTE_DAYS: u64 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfKind {
    KeepWatching,
    Library,
    Discovery,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shelf {
    pub id: &'static str,
    pub label: String,
    pub kind: ShelfKind,
    pub items: Vec<MetaPreview>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn preview_from_history(entry: &HistoryEntry) -> MetaPreview {
    MetaPreview {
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
        genres: entry.genres.clone(),
        runtime: entry.runtime.clone(),
    }
}

fn preview_from_saved(saved: &SavedTitle) -> MetaPreview {
    MetaPreview {
        id: saved.id.clone(),
        kind: saved.kind.clone(),
        name: saved.name.clone(),
        poster: saved.poster.clone(),
        poster_shape: PosterShape::Poster,
        background: saved.background.clone(),
        logo: None,
        description: saved.description.clone(),
        release_info: saved.release_info.clone(),
        released: saved.released.clone(),
        imdb_rating: saved.imdb_rating.clone(),
        genres: saved.genres.clone(),
        runtime: saved.runtime.clone(),
    }
}

fn year_of(item: &MetaPreview) -> Option<i32> {
    let text = item
        .released
        .as_deref()
        .or(item.release_info.as_deref())?
        .trim();
    if text.len() < 4 {
        return None;
    }
    text[..4]
        .parse::<i32>()
        .ok()
        .filter(|y| (1900..=2200).contains(y))
}

fn rating_of(item: &MetaPreview) -> Option<f32> {
    item.imdb_rating
        .as_deref()?
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|r| *r > 0.0)
}

fn days_since_epoch(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i32 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468) as i64
}

fn age_days(item: &MetaPreview, now: u64) -> Option<i64> {
    let text = item.released.as_deref()?.trim();
    let date = text.get(..10)?;
    let mut parts = date.split('-');
    let y: i32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(now as i64 / 86_400 - days_since_epoch(y, m, d))
}

fn current_year(now: u64) -> i32 {
    1970 + (now / 31_556_952) as i32
}

fn qualifies(item: &MetaPreview, started: &HashSet<String>, now: u64) -> bool {
    !started.contains(&item.id)
        && item.poster.as_deref().is_some_and(|p| !p.trim().is_empty())
        && year_of(item).is_some_and(|y| y <= current_year(now))
        && rating_of(item).is_some()
}

fn holiday_items(pool: &[MetaPreview], now: u64) -> Vec<MetaPreview> {
    if holiday_month(now).is_none() {
        return Vec::new();
    }
    pool.iter()
        .filter(|i| i.genres.iter().any(|g| g.eq_ignore_ascii_case("Family")))
        .filter(|i| rating_of(i).is_some_and(|r| r >= 7.0))
        .cloned()
        .collect()
}

fn highly_rated(pool: &[MetaPreview], now: u64) -> Vec<MetaPreview> {
    pool.iter()
        .filter(|i| {
            let floor = if i.kind == "series" { 8.5 } else { 8.0 };
            rating_of(i).is_some_and(|r| r >= floor)
                && age_days(i, now).is_some_and(|d| d > 2 * 365)
        })
        .cloned()
        .collect()
}

fn keep_watching(history: &[HistoryEntry], now: u64) -> Vec<MetaPreview> {
    let mut entries: Vec<&HistoryEntry> = history
        .iter()
        .filter(|e| !e.key.is_empty())
        .filter(|e| now.saturating_sub(e.watched_at) <= WATCHING_DAYS * 86_400)
        .filter(|e| {
            if e.finished {
                return false;
            }
            if e.kind == "series" && !e.episodes.is_empty() {
                e.position_ms >= 120_000 || e.episodes.values().any(|ep| !ep.finished)
            } else {
                e.position_ms >= 120_000
            }
        })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.watched_at));
    entries
        .into_iter()
        .take(SHELF_LEN)
        .map(preview_from_history)
        .collect()
}

fn from_library(saved: &[SavedTitle], started: &HashSet<String>) -> Vec<MetaPreview> {
    let mut items: Vec<&SavedTitle> = saved.iter().filter(|s| !started.contains(&s.id)).collect();
    if items.len() < 4 {
        return Vec::new();
    }
    items.sort_by_key(|s| std::cmp::Reverse(s.saved_at));
    items
        .into_iter()
        .take(SHELF_LEN)
        .map(preview_from_saved)
        .collect()
}

fn dominant_kind(history: &[HistoryEntry], now: u64) -> &'static str {
    let mut movies = 0usize;
    let mut series = 0usize;
    for e in history {
        if now.saturating_sub(e.watched_at) > RECENT_DAYS * 86_400 {
            continue;
        }
        match e.kind.as_str() {
            "series" => series += 1,
            "movie" => movies += 1,
            _ => {}
        }
    }
    if series > movies {
        "series"
    } else {
        "movie"
    }
}

fn genre_candidates(
    history: &[HistoryEntry],
    pool: &[MetaPreview],
    now: u64,
) -> Option<(String, Vec<MetaPreview>)> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for e in history {
        if !e.finished || now.saturating_sub(e.watched_at) > TASTE_DAYS * 86_400 {
            continue;
        }
        for genre in &e.genres {
            *counts.entry(genre.clone()).or_default() += 1;
        }
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().filter(|(_, n)| *n >= 3).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let (genre, _) = ranked.into_iter().next()?;
    let items: Vec<MetaPreview> = pool
        .iter()
        .filter(|item| item.genres.iter().any(|g| g.eq_ignore_ascii_case(&genre)))
        .cloned()
        .collect();
    (!items.is_empty()).then_some((genre, items))
}

fn holiday_month(now: u64) -> Option<u32> {
    // 1970-01-01 was a Thursday; convert days since epoch to (month, day) approximately enough
    // for a seasonal shelf window (Dec 1 .. Jan 1).
    let days = (now / 86_400) as i64;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let _ = y;
    ((m == 12) || (m == 1 && d == 1)).then_some(m as u32)
}

fn candidates(pool: &[MetaPreview], history: &[HistoryEntry], now: u64) -> Vec<Shelf> {
    let mut candidates: Vec<Shelf> = Vec::new();
    let push =
        |candidates: &mut Vec<Shelf>, id: &'static str, label: String, items: Vec<MetaPreview>| {
            if !items.is_empty() {
                candidates.push(Shelf {
                    id,
                    label,
                    kind: ShelfKind::Discovery,
                    items,
                });
            }
        };
    let kind_items = |kind: &str| -> Vec<MetaPreview> {
        pool.iter().filter(|i| i.kind == kind).cloned().collect()
    };
    let dominant = dominant_kind(history, now);
    let other = if dominant == "movie" {
        "series"
    } else {
        "movie"
    };
    let primary_label = if dominant == "series" {
        "Popular series"
    } else {
        "Popular movies"
    };
    push(
        &mut candidates,
        "popular-primary",
        primary_label.to_string(),
        kind_items(dominant),
    );
    if let Some((genre, items)) = genre_candidates(history, pool, now) {
        push(&mut candidates, "genre", format!("More {genre}"), items);
    }
    let secondary_label = if other == "series" {
        "Popular series"
    } else {
        "Popular movies"
    };
    push(
        &mut candidates,
        "popular-secondary",
        secondary_label.to_string(),
        kind_items(other),
    );

    let this_year = current_year(now);
    let new_movies: Vec<MetaPreview> = pool
        .iter()
        .filter(|i| i.kind == "movie")
        .filter(|i| rating_of(i).is_some_and(|r| r >= 6.5))
        .filter(|i| age_days(i, now).is_some_and(|d| (45..=270).contains(&d)))
        .cloned()
        .collect();
    push(
        &mut candidates,
        "new-movies",
        "New movies".to_string(),
        new_movies,
    );
    let new_series: Vec<MetaPreview> = pool
        .iter()
        .filter(|i| i.kind == "series")
        .filter(|i| year_of(i).is_some_and(|y| y >= this_year - 1))
        .filter(|i| rating_of(i).is_some_and(|r| r >= 7.0))
        .cloned()
        .collect();
    push(
        &mut candidates,
        "new-series",
        "New series".to_string(),
        new_series,
    );
    let holiday = holiday_items(pool, now);
    push(
        &mut candidates,
        "holidays",
        "Family films for the holidays".to_string(),
        holiday,
    );
    push(
        &mut candidates,
        "highly-rated",
        "Highly rated".to_string(),
        highly_rated(pool, now),
    );
    candidates
}

fn allocate(mut candidates: Vec<Shelf>, used: &mut HashSet<String>) -> Vec<Shelf> {
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by_key(|&i| candidates[i].items.len());
    let mut alive = vec![false; candidates.len()];
    for i in order {
        let mut items = std::mem::take(&mut candidates[i].items);
        items.retain(|item| used.insert(item.id.clone()));
        items.truncate(SHELF_LEN);
        if !items.is_empty() {
            candidates[i].items = items;
            alive[i] = true;
        }
    }
    let mut out = Vec::new();
    for (i, candidate) in candidates.into_iter().enumerate() {
        if alive[i] && out.len() < MAX_SHELVES {
            out.push(candidate);
        }
    }
    out
}

/// Build Home's shelves. Order is fixed; no title repeats; at most six shelves of twelve.
pub fn build(
    history: &[HistoryEntry],
    saved: &[SavedTitle],
    movies: &[MetaPreview],
    series: &[MetaPreview],
    now: u64,
) -> Vec<Shelf> {
    let started: HashSet<String> = history
        .iter()
        .filter(|e| !e.key.is_empty())
        .map(|e| e.key.clone())
        .collect();
    let mut used: HashSet<String> = HashSet::new();
    let mut shelves: Vec<Shelf> = Vec::new();

    let mut keep = keep_watching(history, now);
    keep.retain(|item| used.insert(item.id.clone()));
    if !keep.is_empty() {
        shelves.push(Shelf {
            id: "keep",
            label: "Keep watching".to_string(),
            kind: ShelfKind::KeepWatching,
            items: keep,
        });
    }
    let mut library = from_library(saved, &started);
    library.retain(|item| used.insert(item.id.clone()));
    if !library.is_empty() {
        shelves.push(Shelf {
            id: "library",
            label: "From your library".to_string(),
            kind: ShelfKind::Library,
            items: library,
        });
    }
    let mut pool: Vec<MetaPreview> = movies
        .iter()
        .chain(series.iter())
        .filter(|item| qualifies(item, &started, now))
        .cloned()
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    pool.retain(|item| seen.insert(item.id.clone()));
    let candidates = candidates(&pool, history, now);
    for shelf in allocate(candidates, &mut used) {
        if shelves.len() >= MAX_SHELVES {
            break;
        }
        shelves.push(shelf);
    }
    shelves
}

pub fn build_now(
    history: &[HistoryEntry],
    saved: &[SavedTitle],
    movies: &[MetaPreview],
    series: &[MetaPreview],
) -> Vec<Shelf> {
    build(history, saved, movies, series, now_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(id: &str, kind: &str, year: &str, rating: &str) -> MetaPreview {
        MetaPreview {
            id: id.into(),
            kind: kind.into(),
            name: id.into(),
            poster: Some("p".into()),
            poster_shape: PosterShape::Poster,
            background: None,
            logo: None,
            description: None,
            release_info: Some(year.into()),
            released: Some(format!("{year}-06-01")),
            imdb_rating: Some(rating.into()),
            genres: vec![],
            runtime: None,
        }
    }

    fn entry(id: &str, kind: &str, pos: i64, finished: bool, watched_at: u64) -> HistoryEntry {
        HistoryEntry {
            key: id.into(),
            kind: kind.into(),
            title: id.into(),
            poster: Some("p".into()),
            position_ms: pos,
            duration_ms: Some(7_200_000),
            progress: if finished { 1.0 } else { 0.5 },
            finished,
            watched_at,
            ..Default::default()
        }
    }

    #[test]
    fn age_days_parses_full_cinemeta_timestamps() {
        let mut item = preview("recent", "movie", "2026", "7.0");
        item.released = Some("2026-12-20T00:00:00.000Z".into());
        let now = 1_800_000_000;
        let age = age_days(&item, now).expect("parsed");
        let today = now as i64 / 86_400;
        assert_eq!(age, today - days_since_epoch(2026, 12, 20));
    }

    #[test]
    fn cold_start_popular_movies_then_series() {
        let movies = vec![
            preview("m1", "movie", "2005", "9.0"),
            preview("m2", "movie", "2010", "8.0"),
        ];
        let series = vec![preview("s1", "series", "2008", "9.2")];
        let shelves = build(&[], &[], &movies, &series, 1_800_000_000);
        assert_eq!(shelves[0].label, "Popular movies");
        assert_eq!(shelves[0].items[0].id, "m1");
        assert!(shelves.iter().any(|s| s.label == "Popular series"));
        assert!(shelves.iter().all(|s| s.label != "Keep watching"));
        assert!(shelves.len() <= 6);
    }

    #[test]
    fn keep_watching_rules() {
        let now = 1_800_000_000;
        let history = vec![
            entry("done", "movie", 7_200_000, true, now - 100),
            entry("early", "movie", 60_000, false, now - 100),
            entry("film", "movie", 3_600_000, false, now - 100),
            entry("stale", "movie", 3_600_000, false, now - 100 * 86_400),
        ];
        let shelves = build(&history, &[], &[], &[], now);
        assert_eq!(shelves.len(), 1);
        assert_eq!(shelves[0].label, "Keep watching");
        let ids: Vec<&str> = shelves[0].items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["film"]);
    }

    #[test]
    fn library_needs_four_and_skips_started() {
        let saved: Vec<SavedTitle> = (0..5)
            .map(|i| SavedTitle {
                id: format!("t{i}"),
                kind: "movie".into(),
                name: format!("T{i}"),
                poster: Some("p".into()),
                saved_at: 10 + i,
                ..Default::default()
            })
            .collect();
        let shelves = build(&[], &saved, &[], &[], 1_800_000_000);
        assert_eq!(shelves[0].label, "From your library");
        assert_eq!(shelves[0].items[0].id, "t4");
        let four = &saved[..4];
        assert_eq!(
            build(&[], four, &[], &[], 1_800_000_000)[0].label,
            "From your library"
        );
        let three = &saved[..3];
        assert!(build(&[], three, &[], &[], 1_800_000_000).is_empty());
        let started = vec![entry("t4", "movie", 3_600_000, false, 1_800_000_000)];
        let shelves = build(&started, &saved, &[], &[], 1_800_000_000);
        let library = shelves
            .iter()
            .find(|s| s.label == "From your library")
            .expect("library shelf");
        assert!(library.items.iter().all(|i| i.id != "t4"));
    }

    #[test]
    fn no_title_repeats_across_shelves_and_max_six() {
        let movies: Vec<MetaPreview> = (0..20)
            .map(|i| preview(&format!("m{i}"), "movie", "2000", "9.0"))
            .collect();
        let series: Vec<MetaPreview> = (0..20)
            .map(|i| preview(&format!("s{i}"), "series", "2000", "9.2"))
            .collect();
        let shelves = build(&[], &[], &movies, &series, 1_800_000_000);
        assert!(shelves.len() <= 6);
        let mut seen = HashSet::new();
        for shelf in &shelves {
            for item in &shelf.items {
                assert!(seen.insert(item.id.clone()), "repeat {}", item.id);
            }
        }
    }

    #[test]
    fn discovery_excludes_unreleased_and_unrated_and_started() {
        let mut movies = vec![
            preview("ok", "movie", "2000", "9.0"),
            preview("future", "movie", "2099", "9.0"),
            preview("started", "movie", "2000", "9.0"),
        ];
        let mut no_rating = preview("unrated", "movie", "2000", "0");
        no_rating.imdb_rating = None;
        movies.push(no_rating);
        let history = vec![entry("started", "movie", 60_000, false, 1_800_000_000)];
        let shelves = build(&history, &[], &movies, &[], 1_800_000_000);
        let ids: Vec<&str> = shelves
            .iter()
            .flat_map(|s| s.items.iter().map(|i| i.id.as_str()))
            .collect();
        assert_eq!(ids, ["ok"]);
    }
}
