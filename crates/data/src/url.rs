//! Addon URL shapes, ported from `addonRepository.canonicalizeUrl` / `buildManifestUrl` and
//! `catalogRepository.buildCatalogUrl`. The query string of a configured addon URL (tokens, profile
//! ids) rides along on every request, as it does in the JS app.

use std::fmt::Write as _;

use crate::catalog::CatalogRequest;

pub const CINEMETA_BASE: &str = "https://v3-cinemeta.strem.io";
pub const OPENSUBTITLES_BASE: &str = "https://opensubtitles-v3.strem.io";
/// The JS app's `DEFAULT_ADDON_URLS`, in its order.
pub const DEFAULT_ADDON_BASES: [&str; 2] = [CINEMETA_BASE, OPENSUBTITLES_BASE];

const MANIFEST_SUFFIX: &str = "/manifest.json";
const CINEMETA_LEGACY: &str = "://cinemeta-v3.strem.io";

/// Trim, drop trailing slashes and a `/manifest.json` suffix before the query, keep the query.
pub fn canonicalize(url: &str) -> String {
    let (path, query) = split_query(url.trim());
    let path = if path.to_ascii_lowercase().ends_with(MANIFEST_SUFFIX) {
        &path[..path.len() - MANIFEST_SUFFIX.len()]
    } else {
        path
    };
    format!("{}{query}", path.trim_end_matches('/'))
}

/// The legacy `cinemeta-v3.strem.io` host, which the JS app rewrites to [`CINEMETA_BASE`].
pub fn normalize_cinemeta(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    ["https", "http"]
        .iter()
        .filter_map(|scheme| {
            let needle = format!("{scheme}{CINEMETA_LEGACY}");
            lower.find(&needle).map(|start| (start, needle.len()))
        })
        .min()
        .map_or_else(
            || url.to_owned(),
            |(start, len)| format!("{}{CINEMETA_BASE}{}", &url[..start], &url[start + len..]),
        )
}

pub fn manifest_url(base: &str) -> String {
    with_path(base, MANIFEST_SUFFIX)
}

pub fn catalog_url(base: &str, request: &CatalogRequest) -> String {
    let tail = if request.extra.is_empty() {
        if request.skip > 0 {
            format!(
                "/catalog/{}/{}/skip={}.json",
                request.kind, request.catalog_id, request.skip
            )
        } else {
            format!("/catalog/{}/{}.json", request.kind, request.catalog_id)
        }
    } else {
        let mut args = request.extra.clone();
        if request.skip > 0 && !args.iter().any(|(name, _)| name == "skip") {
            args.push(("skip".to_owned(), request.skip.to_string()));
        }
        let query = args
            .iter()
            .map(|(name, value)| format!("{}={}", encode_component(name), encode_component(value)))
            .collect::<Vec<_>>()
            .join("&");
        format!(
            "/catalog/{}/{}/{query}.json",
            request.kind, request.catalog_id
        )
    };
    with_path(base, &tail)
}

pub fn meta_url(base: &str, kind: &str, id: &str) -> String {
    with_path(base, &format!("/meta/{kind}/{id}.json"))
}

/// The stream resource URL (`/stream/{type}/{id}.json`), carrying the addon query unchanged.
pub fn stream_url(base: &str, kind: &str, id: &str) -> String {
    with_path(base, &format!("/stream/{kind}/{id}.json"))
}

/// `encodeURIComponent`: the unreserved set is kept, everything else is percent-encoded.
pub fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn with_path(base: &str, tail: &str) -> String {
    let clean = canonicalize(base);
    let (path, query) = split_query(&clean);
    format!("{path}{tail}{query}")
}

/// The base without its query, and the query with its `?` (empty when there is none).
fn split_query(url: &str) -> (&str, &str) {
    match url.find('?') {
        Some(index) => (url[..index].trim_end_matches('/'), &url[index..]),
        None => (url.trim_end_matches('/'), ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalize_strips_the_manifest_suffix_and_slashes() {
        assert_eq!(
            canonicalize(" https://a.example/manifest.json "),
            "https://a.example"
        );
        assert_eq!(canonicalize("https://a.example/x/"), "https://a.example/x");
        assert_eq!(
            canonicalize("https://a.example/x/MANIFEST.JSON?k=v"),
            "https://a.example/x?k=v"
        );
    }

    #[test]
    fn manifest_and_meta_urls_keep_the_query() {
        assert_eq!(
            manifest_url("https://a.example/x/?k=v"),
            "https://a.example/x/manifest.json?k=v"
        );
        assert_eq!(
            meta_url(CINEMETA_BASE, "movie", "tt0111161"),
            "https://v3-cinemeta.strem.io/meta/movie/tt0111161.json"
        );
    }

    #[test]
    fn catalog_urls_follow_the_js_shapes() {
        let top = CatalogRequest::new("movie", "top");
        assert_eq!(
            catalog_url(CINEMETA_BASE, &top),
            "https://v3-cinemeta.strem.io/catalog/movie/top.json"
        );
        assert_eq!(
            catalog_url(CINEMETA_BASE, &top.clone().with_skip(20)),
            "https://v3-cinemeta.strem.io/catalog/movie/top/skip=20.json"
        );
        let genre = CatalogRequest::new("movie", "year")
            .with_extra("genre", "Sci Fi")
            .with_skip(100);
        assert_eq!(
            catalog_url(CINEMETA_BASE, &genre),
            "https://v3-cinemeta.strem.io/catalog/movie/year/genre=Sci%20Fi&skip=100.json"
        );
        assert_eq!(
            catalog_url("https://a.example/?token=t", &top),
            "https://a.example/catalog/movie/top.json?token=t"
        );
    }

    #[test]
    fn encode_component_matches_encode_uri_component() {
        assert_eq!(encode_component("a b&c(d)!"), "a%20b%26c(d)!");
    }

    #[test]
    fn legacy_cinemeta_host_is_rewritten() {
        assert_eq!(
            normalize_cinemeta("https://cinemeta-v3.strem.io/manifest.json"),
            "https://v3-cinemeta.strem.io/manifest.json"
        );
        assert_eq!(
            normalize_cinemeta("https://other.example/x"),
            "https://other.example/x"
        );
    }

    #[test]
    fn default_addon_list_matches_the_js_app() {
        assert_eq!(
            DEFAULT_ADDON_BASES,
            [
                "https://v3-cinemeta.strem.io",
                "https://opensubtitles-v3.strem.io"
            ]
        );
    }
}
