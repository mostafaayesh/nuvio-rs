//! Local saved library: shows and movies the user pins from Detail. Persisted atomically as
//! `library.json` under the cache/data root; the TorBox download list is no longer the Library
//! page. Entries carry catalog metadata and artwork URLs only (no URLs/tokens are invented here).

use std::fs;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use nuvio_data::{Meta, MetaPreview, PosterShape};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SavedTitle {
    pub id: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub release_info: Option<String>,
    #[serde(default)]
    pub released: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub imdb_rating: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub saved_at: u64,
}

fn default_kind() -> String {
    "movie".to_string()
}

impl SavedTitle {
    pub fn to_preview(&self) -> MetaPreview {
        MetaPreview {
            id: self.id.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            poster: self.poster.clone(),
            poster_shape: PosterShape::Poster,
            background: self.background.clone(),
            logo: None,
            description: self.description.clone(),
            release_info: self.release_info.clone(),
            released: self.released.clone(),
            imdb_rating: self.imdb_rating.clone(),
            genres: self.genres.clone(),
            runtime: self.runtime.clone(),
        }
    }
}

static STORE: OnceLock<Mutex<Option<Vec<SavedTitle>>>> = OnceLock::new();

fn store() -> &'static Mutex<Option<Vec<SavedTitle>>> {
    STORE.get_or_init(|| Mutex::new(None))
}

fn library_path() -> Option<std::path::PathBuf> {
    Some(crate::cache::data_root()?.join("library.json"))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_locked(guard: &mut Option<Vec<SavedTitle>>) -> &mut Vec<SavedTitle> {
    if guard.is_none() {
        let entries = library_path()
            .and_then(|path| fs::read(&path).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<SavedTitle>>(&bytes).ok())
            .unwrap_or_default();
        *guard = Some(entries);
    }
    guard.as_mut().expect("library loaded")
}

fn save(entries: &[SavedTitle]) {
    let Some(path) = library_path() else {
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

fn saved_from_meta(meta: &Meta) -> SavedTitle {
    SavedTitle {
        id: meta.id.clone(),
        kind: if meta.kind.is_empty() {
            default_kind()
        } else {
            meta.kind.clone()
        },
        name: meta.name.clone(),
        poster: meta.poster.clone(),
        background: meta.background.clone(),
        release_info: meta.release_info.clone(),
        released: meta.released.clone(),
        description: meta.description.clone(),
        imdb_rating: meta.imdb_rating.clone(),
        genres: meta.genres.clone(),
        runtime: meta.runtime.clone(),
        saved_at: now_secs(),
    }
}

fn apply_toggle(entries: &mut Vec<SavedTitle>, meta: &Meta) -> bool {
    if let Some(pos) = entries.iter().position(|entry| entry.id == meta.id) {
        entries.remove(pos);
        false
    } else {
        entries.insert(0, saved_from_meta(meta));
        true
    }
}

/// All saved titles, newest saved first.
pub fn list() -> Vec<SavedTitle> {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    load_locked(&mut guard).clone()
}

pub fn is_saved(id: &str) -> bool {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    load_locked(&mut guard).iter().any(|entry| entry.id == id)
}

/// Add the title to the library, or remove it if already saved. Returns the new saved state.
pub fn toggle(meta: &Meta) -> bool {
    let mut guard = store().lock().unwrap_or_else(|p| p.into_inner());
    let entries = load_locked(&mut guard);
    let saved = apply_toggle(entries, meta);
    save(entries);
    saved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(kind: &str, id: &str, name: &str) -> Meta {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "type": kind,
            "name": name,
            "poster": "https://images.metahub.space/poster/medium/tt1/img",
            "releaseInfo": "2021",
            "imdbRating": "8.0",
            "genres": ["Sci-Fi"]
        }))
        .expect("meta")
    }

    #[test]
    fn toggle_adds_then_removes_and_stores_catalog_metadata() {
        let mut entries = Vec::new();
        let meta = sample("movie", "tt1", "Dune");
        assert!(apply_toggle(&mut entries, &meta));
        assert_eq!(entries.len(), 1);
        let saved = &entries[0];
        assert_eq!(saved.id, "tt1");
        assert_eq!(saved.kind, "movie");
        assert_eq!(saved.name, "Dune");
        assert_eq!(saved.release_info.as_deref(), Some("2021"));
        assert_eq!(saved.genres, vec!["Sci-Fi".to_string()]);
        let preview = saved.to_preview();
        assert_eq!(preview.id, "tt1");
        assert_eq!(preview.poster, saved.poster);

        assert!(!apply_toggle(&mut entries, &meta));
        assert!(entries.is_empty());
    }
}
