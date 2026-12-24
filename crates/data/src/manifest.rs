//! The addon manifest, served at `/manifest.json`: what the addon is, which resources it answers and
//! for which types. The shape is Stremio's; `addonRepository.mapManifest` in the JS app reads the same
//! fields.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: Option<String>,
    pub logo: Option<String>,
    pub background: Option<String>,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub id_prefixes: Vec<String>,
    #[serde(default)]
    pub resources: Vec<Resource>,
    #[serde(default)]
    pub catalogs: Vec<CatalogDescriptor>,
    #[serde(default)]
    pub behavior_hints: BehaviorHints,
}

impl Manifest {
    /// Whether the addon answers `resource` (`catalog`, `meta`, ...) for `kind`. A resource with no
    /// types of its own inherits the manifest's, and an empty list means every type, as in the JS
    /// app's `resourceSupportsType`.
    pub fn serves(&self, resource: &str, kind: &str) -> bool {
        self.resources.iter().any(|entry| {
            let (name, types) = match entry {
                Resource::Name(name) => (name.as_str(), None),
                Resource::Full(full) => (full.name.as_str(), full.types.as_deref()),
            };
            let types = types.unwrap_or(&self.types);
            name == resource
                && (types.is_empty() || types.iter().any(|t| t.eq_ignore_ascii_case(kind)))
        })
    }
}

/// A resource is either a bare name (`"meta"`) or an object with its own types and id prefixes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Resource {
    Name(String),
    Full(ResourceObject),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceObject {
    pub name: String,
    pub types: Option<Vec<String>>,
    pub id_prefixes: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDescriptor {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub extra: Vec<ExtraDescriptor>,
    #[serde(default)]
    pub extra_supported: Vec<String>,
    #[serde(default)]
    pub extra_required: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraDescriptor {
    pub name: String,
    #[serde(default)]
    pub is_required: bool,
    pub options: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BehaviorHints {
    pub adult: bool,
    pub configurable: bool,
    pub configuration_required: bool,
}

#[cfg(test)]
mod tests {
    use super::Manifest;
    use crate::fixtures::CINEMETA_MANIFEST;
    use crate::parse_json;

    #[test]
    fn parses_the_cinemeta_manifest() {
        let manifest: Manifest = parse_json(CINEMETA_MANIFEST).unwrap();
        assert_eq!(manifest.id, "com.linvo.cinemeta");
        assert_eq!(manifest.version, "3.0.14");
        assert_eq!(manifest.name, "Cinemeta");
        assert_eq!(manifest.types, ["movie", "series"]);
        assert_eq!(manifest.id_prefixes, ["tt"]);
        assert_eq!(manifest.catalogs.len(), 5);
        assert_eq!(manifest.catalogs[0].kind, "movie");
        assert_eq!(manifest.catalogs[0].id, "top");
        assert_eq!(manifest.catalogs[0].name, "Popular");
        assert_eq!(
            manifest.catalogs[0].extra_supported,
            ["search", "genre", "skip"]
        );
        assert!(!manifest.behavior_hints.adult);
    }

    #[test]
    fn parses_the_comet_manifest_as_stream_only() {
        let manifest: Manifest = parse_json(crate::fixtures::COMET_MANIFEST).unwrap();
        assert_eq!(manifest.id, "comet.elfhosted.com");
        assert_eq!(manifest.name, "Comet | ElfHosted");
        assert!(manifest.catalogs.is_empty());
        assert!(manifest.serves("stream", "movie"));
        assert!(manifest.serves("stream", "series"));
        assert!(!manifest.serves("catalog", "movie"));
        assert!(!manifest.serves("meta", "movie"));
    }

    #[test]
    fn catalog_extras_keep_required_flags() {
        let manifest: Manifest = parse_json_manifest(CINEMETA_MANIFEST);
        let year = manifest
            .catalogs
            .iter()
            .find(|c| c.kind == "movie" && c.id == "year")
            .unwrap();
        assert_eq!(year.extra_required, ["genre"]);
        assert!(year.extra[0].is_required);
        assert_eq!(year.extra[0].name, "genre");
        assert!(!year.extra[1].is_required);
    }

    #[test]
    fn serves_checks_resource_and_type() {
        let manifest = parse_json_manifest(CINEMETA_MANIFEST);
        assert!(manifest.serves("catalog", "movie"));
        assert!(manifest.serves("meta", "series"));
        assert!(!manifest.serves("subtitles", "movie"));
        assert!(!manifest.serves("catalog", "channel"));
    }

    #[test]
    fn object_resources_carry_their_own_types() {
        let manifest = parse_json_manifest(
            r#"{"id":"x","version":"1","name":"x","types":["movie"],
                "resources":["catalog",{"name":"stream","types":["series"]}]}"#,
        );
        assert!(manifest.serves("stream", "series"));
        assert!(!manifest.serves("stream", "movie"));
        assert!(manifest.serves("catalog", "movie"));
    }

    fn parse_json_manifest(body: &str) -> Manifest {
        parse_json(body).unwrap()
    }
}
