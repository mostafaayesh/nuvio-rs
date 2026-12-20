//! The addon list and the manifest fetch. The default list is the JS app's `DEFAULT_ADDON_URLS`
//! (see [`crate::url::DEFAULT_ADDON_BASES`]).

use crate::http::Http;
use crate::manifest::Manifest;
use crate::url::{canonicalize, manifest_url, normalize_cinemeta};
use crate::{parse_json, ProtocolError};

/// One configured addon: its base URL (no `/manifest.json`, any query kept) and its manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addon {
    pub base_url: String,
    pub manifest: Manifest,
}

/// The base is canonicalised first, so `…/manifest.json` and a legacy Cinemeta host resolve the
/// same way the JS app's `addonRepository` resolves them.
pub fn fetch_manifest(http: &dyn Http, base: &str) -> Result<Addon, ProtocolError> {
    let base_url = normalize_cinemeta(&canonicalize(base));
    let body = http.get(&manifest_url(&base_url))?;
    let manifest = parse_json(&body)?;
    Ok(Addon { base_url, manifest })
}

/// One result per base, in order: a failing addon is reported next to the ones that loaded.
pub fn fetch_manifests(http: &dyn Http, bases: &[&str]) -> Vec<Result<Addon, ProtocolError>> {
    bases
        .iter()
        .map(|base| fetch_manifest(http, base))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{fetch_manifest, fetch_manifests};
    use crate::fixtures::CINEMETA_MANIFEST;
    use crate::http::FetchError;
    use crate::testing::Canned;
    use crate::url::{CINEMETA_BASE, DEFAULT_ADDON_BASES};
    use crate::ProtocolError;

    const CINEMETA_MANIFEST_URL: &str = "https://v3-cinemeta.strem.io/manifest.json";

    #[test]
    fn legacy_host_is_fetched_from_the_canonical_one() {
        let http = Canned::new(&[(CINEMETA_MANIFEST_URL, CINEMETA_MANIFEST)]);
        let addon = fetch_manifest(&http, "https://cinemeta-v3.strem.io/").unwrap();
        assert_eq!(addon.base_url, CINEMETA_BASE);
        assert_eq!(addon.manifest.name, "Cinemeta");
    }

    #[test]
    fn a_failing_default_addon_is_reported_beside_the_others() {
        let http = Canned::new(&[(CINEMETA_MANIFEST_URL, CINEMETA_MANIFEST)]);
        let results = fetch_manifests(&http, &DEFAULT_ADDON_BASES);
        assert_eq!(results.len(), 2);
        assert_eq!(
            results[0].as_ref().unwrap().manifest.id,
            "com.linvo.cinemeta"
        );
        assert_eq!(
            results[1],
            Err(ProtocolError::Fetch(FetchError::Status(404)))
        );
    }

    #[test]
    fn an_unparsable_manifest_is_a_parse_error() {
        let http = Canned::new(&[(CINEMETA_MANIFEST_URL, "not json")]);
        let result = fetch_manifest(&http, CINEMETA_BASE);
        assert!(matches!(result, Err(ProtocolError::Parse(_))));
    }
}
