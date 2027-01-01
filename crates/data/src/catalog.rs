//! The catalog request and response. `/catalog/{type}/{id}.json` takes the extras as path segments
//! (`/catalog/movie/year/genre=2025&skip=100.json`); the response is a page of meta previews.

use serde::{Deserialize, Deserializer};

use crate::http::Http;
use crate::url::catalog_url;
use crate::{parse_titles, ProtocolError};

/// One catalog page: the type and catalog id from the manifest, the extras, and the offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRequest {
    pub kind: String,
    pub catalog_id: String,
    pub extra: Vec<(String, String)>,
    pub skip: u32,
}

impl CatalogRequest {
    pub fn new(kind: &str, catalog_id: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            catalog_id: catalog_id.to_owned(),
            extra: Vec::new(),
            skip: 0,
        }
    }

    pub fn with_extra(mut self, name: &str, value: &str) -> Self {
        self.extra.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn with_skip(mut self, skip: u32) -> Self {
        self.skip = skip;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatalogResponse {
    #[serde(default)]
    pub metas: Vec<MetaPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetaPreview {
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
    pub imdb_rating: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    /// Runtime string from the catalog preview, e.g. "167 min" (Cinemeta top catalogs include it).
    #[serde(default)]
    pub runtime: Option<String>,
}

impl MetaPreview {
    /// Runtime in minutes parsed from the preview's `runtime` string ("167 min" or "2h 47m").
    pub fn runtime_minutes(&self) -> Option<u32> {
        let text = self.runtime.as_deref()?.trim();
        if text.is_empty() {
            return None;
        }
        let lower = text.to_ascii_lowercase();
        if let Some((h, m)) = lower.split_once('h') {
            let hours: u32 = h.trim().parse().ok()?;
            let mins: u32 = m.trim().trim_end_matches('m').trim().parse().unwrap_or(0);
            let total = hours * 60 + mins;
            return (total > 0).then_some(total);
        }
        let first = lower.split_whitespace().next()?;
        let mins: u32 = first.parse().ok()?;
        (mins > 0).then_some(mins)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PosterShape {
    #[default]
    Poster,
    Landscape,
    Square,
}

impl PosterShape {
    /// Unknown or missing shapes are posters, as in the JS app's `mapMeta`.
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "landscape" => Self::Landscape,
            "square" => Self::Square,
            _ => Self::Poster,
        }
    }
}

pub(crate) fn poster_shape_or_default<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<PosterShape, D::Error> {
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(PosterShape::parse(raw.as_deref().unwrap_or_default()))
}

pub fn fetch_catalog(
    http: &dyn Http,
    base: &str,
    request: &CatalogRequest,
) -> Result<CatalogResponse, ProtocolError> {
    let body = http.get(&catalog_url(base, request))?;
    parse_titles(&body)
}

#[cfg(test)]
mod tests {
    use super::{fetch_catalog, CatalogRequest, CatalogResponse, PosterShape};
    use crate::fixtures::CINEMETA_CATALOG_MOVIE_TOP;
    use crate::http::FetchError;
    use crate::parse_json;
    use crate::testing::Canned;
    use crate::url::CINEMETA_BASE;
    use crate::ProtocolError;

    #[test]
    fn parses_a_cinemeta_catalog_page() {
        let page: CatalogResponse = parse_json(CINEMETA_CATALOG_MOVIE_TOP).unwrap();
        assert_eq!(page.metas.len(), 2);
        let first = &page.metas[0];
        assert_eq!(first.id, "tt45368240");
        assert_eq!(first.kind, "movie");
        assert_eq!(first.name, "You Can See Everything");
        assert_eq!(first.poster_shape, PosterShape::Poster);
        assert_eq!(first.release_info.as_deref(), Some("2026"));
        assert_eq!(first.genres, ["Documentary", "Biography"]);
        let second = &page.metas[1];
        assert_eq!(second.released, None);
        assert_eq!(second.imdb_rating.as_deref(), Some(""));
    }

    #[test]
    fn poster_shape_is_normalised_like_the_js_app() {
        let page: CatalogResponse = parse_json(
            r#"{"metas":[
                {"id":"a","type":"movie","posterShape":"landscape"},
                {"id":"b","type":"movie","posterShape":"SQUARE"},
                {"id":"c","type":"movie","posterShape":"nope"},
                {"id":"d","type":"movie"}
            ]}"#,
        )
        .unwrap();
        let shapes: Vec<PosterShape> = page.metas.iter().map(|m| m.poster_shape).collect();
        assert_eq!(
            shapes,
            [
                PosterShape::Landscape,
                PosterShape::Square,
                PosterShape::Poster,
                PosterShape::Poster
            ]
        );
    }

    #[test]
    fn fetch_catalog_asks_for_the_catalog_url() {
        let http = Canned::new(&[(
            "https://v3-cinemeta.strem.io/catalog/movie/top.json",
            CINEMETA_CATALOG_MOVIE_TOP,
        )]);
        let page =
            fetch_catalog(&http, CINEMETA_BASE, &CatalogRequest::new("movie", "top")).unwrap();
        assert_eq!(page.metas.len(), 2);
    }

    #[test]
    fn fetch_catalog_reports_a_status_failure() {
        let http = Canned::new(&[]);
        let result = fetch_catalog(&http, CINEMETA_BASE, &CatalogRequest::new("movie", "top"));
        assert_eq!(result, Err(ProtocolError::Fetch(FetchError::Status(404))));
    }
}
