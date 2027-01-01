//! The meta request and response: `/meta/{type}/{id}.json`, answered with the full item and, for a
//! series, its episodes as `videos`.

use serde::Deserialize;

use crate::catalog::{poster_shape_or_default, PosterShape};
use crate::http::Http;
use crate::url::meta_url;
use crate::{parse_titles, ProtocolError};

/// Cinemeta sends `null` for empty list fields (for example `"director": null` on series);
/// deserialize that as an empty list instead of failing the whole title.
fn null_as_empty_list<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default, deserialize_with = "poster_shape_or_default")]
    pub poster_shape: PosterShape,
    pub background: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub released: Option<String>,
    pub runtime: Option<String>,
    pub imdb_rating: Option<String>,
    #[serde(default, deserialize_with = "null_as_empty_list")]
    pub genres: Vec<String>,
    #[serde(default, deserialize_with = "null_as_empty_list")]
    pub director: Vec<String>,
    #[serde(default, deserialize_with = "null_as_empty_list")]
    pub cast: Vec<String>,
    #[serde(default, deserialize_with = "null_as_empty_list")]
    pub videos: Vec<Video>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    /// Cinemeta sends episode names in `name` (its `title` key is usually `null`); older
    /// fixtures use `title`. Both are read here; [`Video::display_title`] picks whichever exists.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    pub released: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub overview: Option<String>,
    pub thumbnail: Option<String>,
}

impl Video {
    /// The episode's readable name from either Cinemeta's `name` or the fixture `title`.
    pub fn display_title(&self) -> Option<&str> {
        self.title
            .as_deref()
            .filter(|value| !value.is_empty())
            .or_else(|| self.name.as_deref().filter(|value| !value.is_empty()))
    }
}

#[derive(Deserialize)]
struct MetaResponse {
    meta: Option<Meta>,
}

/// A missing item is [`ProtocolError::NotFound`]: addons answer `{"meta": null}` for an unknown id.
pub fn fetch_meta(
    http: &dyn Http,
    base: &str,
    kind: &str,
    id: &str,
) -> Result<Meta, ProtocolError> {
    let body = http.get(&meta_url(base, kind, id))?;
    parse_titles::<MetaResponse>(&body)?
        .meta
        .ok_or(ProtocolError::NotFound)
}

#[cfg(test)]
mod tests {
    use super::{fetch_meta, Meta};
    use crate::catalog::PosterShape;
    use crate::fixtures::CINEMETA_META_SHAWSHANK;
    use crate::parse_json;
    use crate::testing::Canned;
    use crate::url::CINEMETA_BASE;
    use crate::ProtocolError;

    #[test]
    fn parses_a_cinemeta_movie() {
        let response: super::MetaResponse = parse_json(CINEMETA_META_SHAWSHANK).unwrap();
        let meta = response.meta.unwrap();
        assert_eq!(meta.id, "tt0111161");
        assert_eq!(meta.kind, "movie");
        assert_eq!(meta.name, "The Shawshank Redemption");
        assert_eq!(meta.genres, ["Drama"]);
        assert_eq!(meta.director, ["Frank Darabont"]);
        assert_eq!(meta.imdb_rating.as_deref(), Some("9.3"));
        assert_eq!(meta.runtime.as_deref(), Some("142 min"));
        assert_eq!(meta.poster_shape, PosterShape::Poster);
        assert!(meta.videos.is_empty());
    }

    #[test]
    fn parses_cinemeta_nulls_and_episode_names() {
        let meta: Meta = parse_json(
            r#"{"id":"tt0386676","type":"series","name":"The Office",
                "director":null,"cast":["Steve Carell"],"genres":null,
                "videos":[{"id":"tt0386676:1:1","name":"Pilot","title":null,
                    "season":1,"episode":1,"overview":"First day."}]}"#,
        )
        .unwrap();
        assert!(meta.director.is_empty());
        assert!(meta.genres.is_empty());
        assert_eq!(meta.videos[0].display_title(), Some("Pilot"));
    }

    #[test]
    fn parses_series_episodes() {
        let meta: Meta = parse_json(
            r#"{"id":"tt1","type":"series","name":"Show","videos":[
                {"id":"tt1:1:1","title":"Pilot","season":1,"episode":1,"released":"2020-01-01T00:00:00.000Z"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(meta.videos[0].id, "tt1:1:1");
        assert_eq!(meta.videos[0].season, Some(1));
        assert_eq!(meta.videos[0].episode, Some(1));
        assert_eq!(meta.videos[0].title.as_deref(), Some("Pilot"));
    }

    #[test]
    fn fetch_meta_asks_for_the_meta_url() {
        let http = Canned::new(&[(
            "https://v3-cinemeta.strem.io/meta/movie/tt0111161.json",
            CINEMETA_META_SHAWSHANK,
        )]);
        let meta = fetch_meta(&http, CINEMETA_BASE, "movie", "tt0111161").unwrap();
        assert_eq!(meta.name, "The Shawshank Redemption");
    }

    #[test]
    fn fetch_meta_maps_a_null_meta_to_not_found() {
        let http = Canned::new(&[(
            "https://v3-cinemeta.strem.io/meta/movie/tt0.json",
            r#"{"meta":null}"#,
        )]);
        let result = fetch_meta(&http, CINEMETA_BASE, "movie", "tt0");
        assert_eq!(result, Err(ProtocolError::NotFound));
    }
}
