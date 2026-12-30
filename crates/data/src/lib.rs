//! data: the Stremio addon-protocol client, pure Rust and transport-agnostic.
//!
//! Ported from the JS app's `addonRepository.js` (manifest URL and mapping), `catalogRepository.js`
//! (catalog URL and meta mapping) and its `DEFAULT_ADDON_URLS`. MANIFEST, CATALOG, META and STREAMS
//! (the Comet-compatible stream locator response) are modelled. Subtitles and addon-catalog
//! discovery (`addonCatalogs`) are not modelled yet.
//!
//! Every request goes through the [`Http`] trait. [`NetHttp`] is the default implementation, a bounded
//! GET over `nuvio_net`; the tests use a canned implementation and never touch the network.

pub mod addon;
pub mod catalog;
pub mod http;
pub mod manifest;
pub mod meta;
pub mod skip;
pub mod stream;
pub mod torbox;
pub mod url;

#[cfg(test)]
mod fixtures;

#[cfg(test)]
mod testing {
    use std::collections::BTreeMap;

    use crate::http::{FetchError, Http};

    /// Serves canned bodies by exact URL and answers 404 for anything else.
    pub struct Canned(BTreeMap<String, String>);

    impl Canned {
        pub fn new(pairs: &[(&str, &str)]) -> Self {
            Self(
                pairs
                    .iter()
                    .map(|(url, body)| ((*url).to_owned(), (*body).to_owned()))
                    .collect(),
            )
        }
    }

    impl Http for Canned {
        fn get(&self, url: &str) -> Result<String, FetchError> {
            self.0.get(url).cloned().ok_or(FetchError::Status(404))
        }
    }
}

pub use addon::{fetch_manifest, fetch_manifests, Addon};
pub use catalog::{fetch_catalog, CatalogRequest, CatalogResponse, MetaPreview, PosterShape};
pub use http::{FetchError, Http, NetHttp};
pub use manifest::Manifest;
pub use meta::{fetch_meta, Meta, Video};
pub use skip::{
    fetch_segments as fetch_introdb_segments, Segment as SkipSegment,
    SegmentKind as SkipSegmentKind,
};
pub use stream::{fetch_streams, ProxyHeaders, Stream, StreamHints};
pub use torbox::{
    CachedTorrent, CreatedTorrent, DeviceAuthPoll, DeviceAuthStart, DownloadItem, Method,
    NetTransport, Request, Response, TorBoxClient, TorBoxError, TorBoxItemKind, TorBoxUser,
    TorrentFile, TorrentInfo, Transport,
};
pub use url::DEFAULT_ADDON_BASES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    Fetch(FetchError),
    Parse(String),
    NotFound,
}

impl From<FetchError> for ProtocolError {
    fn from(error: FetchError) -> Self {
        Self::Fetch(error)
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, ProtocolError> {
    serde_json::from_str(body).map_err(|error| ProtocolError::Parse(error.to_string()))
}
