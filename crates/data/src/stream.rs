//! Streams resource: `GET /stream/{type}/{id}.json`.
//!
//! Comet (the first stream addon wired in) answers with `{"streams": [...]}` where each stream is
//! either a debrid playback URL (`url`) or a torrent locator (`infoHash` + optional `fileIdx`,
//! `sources`). Music/subtitle addons also use `title` and `externalUrl`; all fields are kept so
//! the UI layer owns presentation.

use serde::Deserialize;

use crate::http::Http;
use crate::url::stream_url;
use crate::{parse_json, ProtocolError};

/// One stream entry as the addon sent it. Absent optional fields stay `None`/empty.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// Comet puts its formatted title line here (the JS app's `stream.description`).
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub external_url: Option<String>,
    #[serde(default)]
    pub info_hash: Option<String>,
    #[serde(default)]
    pub file_idx: Option<u32>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub behavior_hints: StreamHints,
}

/// `behaviorHints` fields Nuvio reads for presentation and torrent selection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamHints {
    #[serde(default)]
    pub binge_group: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    /// The addon's byte size; Comet sends `-1` for an unknown size, which maps to `None`.
    #[serde(default, deserialize_with = "signed_size")]
    pub video_size: Option<u64>,
    #[serde(default)]
    pub video_hash: Option<String>,
    #[serde(default)]
    pub proxy_headers: Option<ProxyHeaders>,
}

fn signed_size<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<i64>::deserialize(deserializer)?;
    Ok(value.filter(|size| *size >= 0).map(|size| size as u64))
}

/// Proxy request headers an addon can attach to a stream URL (Stremio protocol).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ProxyHeaders {
    #[serde(default)]
    pub request: std::collections::BTreeMap<String, String>,
}

/// The response envelope; `cacheMaxAge` etc. ride along and are ignored.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StreamResponse {
    #[serde(default)]
    streams: Vec<Stream>,
}

/// Fetch the stream list for `type`/`id` (e.g. `movie`/`tt1254207` or `series`/`tt0944947:1:1`).
pub fn fetch_streams(
    http: &dyn Http,
    base: &str,
    kind: &str,
    id: &str,
) -> Result<Vec<Stream>, ProtocolError> {
    let body = http.get(&stream_url(base, kind, id))?;
    let response: StreamResponse = parse_json(&body)?;
    Ok(response.streams)
}

#[cfg(test)]
mod tests {
    use super::{fetch_streams, Stream, StreamHints};
    use crate::fixtures::COMET_STREAMS;
    use crate::http::FetchError;
    use crate::testing::Canned;
    use crate::url::stream_url;
    use crate::ProtocolError;

    const COMET: &str = "https://comet.example/u/abc?token=x";

    #[test]
    fn stream_url_keeps_the_addon_path_query_and_id_form() {
        assert_eq!(
            stream_url(COMET, "series", "tt0944947:1:2"),
            "https://comet.example/u/abc/stream/series/tt0944947:1:2.json?token=x"
        );
        assert_eq!(
            stream_url("https://addon.example/", "movie", "tt1254207"),
            "https://addon.example/stream/movie/tt1254207.json"
        );
    }

    #[test]
    fn parses_comet_debrid_and_torrent_streams() {
        let http = Canned::new(&[(&stream_url(COMET, "movie", "tt1254207"), COMET_STREAMS)]);
        let streams = fetch_streams(&http, COMET, "movie", "tt1254207").unwrap();
        assert_eq!(streams.len(), 2);

        let debrid = &streams[0];
        assert_eq!(debrid.name.as_deref(), Some("Comet RD 4K"));
        assert_eq!(
            debrid.description.as_deref(),
            Some("Big Buck Bunny 4K HDR10")
        );
        assert_eq!(
            debrid.url.as_deref(),
            Some("https://comet.example/playback/abc123/0/0/-1/-1?name=x")
        );
        assert_eq!(debrid.info_hash, None);
        assert_eq!(
            debrid.behavior_hints.binge_group.as_deref(),
            Some("comet|rd|abc123")
        );
        assert_eq!(debrid.behavior_hints.video_size, Some(4294967296));
        assert_eq!(
            debrid.behavior_hints.filename.as_deref(),
            Some("Big.Buck.Bunny.2024.2160p.HDR10.DV.mkv")
        );

        let torrent = &streams[1];
        assert_eq!(torrent.url, None);
        assert_eq!(torrent.info_hash.as_deref(), Some("ABC123"));
        assert_eq!(torrent.file_idx, Some(2));
        assert_eq!(
            torrent.sources,
            ["dht:ABC123", "tracker:https://tr.example/a"]
        );
        assert_eq!(
            torrent.behavior_hints.binge_group.as_deref(),
            Some("comet|torrent|ABC123")
        );
        assert_eq!(torrent.behavior_hints.video_size, Some(4294967296));
        assert_eq!(
            torrent.behavior_hints.filename.as_deref(),
            Some("Big.Buck.Bunny.2024.2160p.HDR10.DV.mkv")
        );
    }

    #[test]
    fn parses_standard_stream_fields_and_defaults() {
        let body = r#"{"streams":[
            {"title":"720p","url":"https://cdn.example/video.m3u8","externalUrl":"https://site.example/movie",
             "behaviorHints":{"proxyHeaders":{"request":{"Referer":"https://site.example"}}}},
            {"infoHash":"deadbeef"},
            {}
        ]}"#;
        let http = Canned::new(&[("https://addon.example/stream/movie/tt1.json", body)]);
        let streams = fetch_streams(&http, "https://addon.example/", "movie", "tt1").unwrap();
        assert_eq!(streams.len(), 3);
        assert_eq!(streams[0].title.as_deref(), Some("720p"));
        assert_eq!(
            streams[0].external_url.as_deref(),
            Some("https://site.example/movie")
        );
        assert_eq!(
            streams[0]
                .behavior_hints
                .proxy_headers
                .as_ref()
                .unwrap()
                .request
                .get("Referer")
                .map(String::as_str),
            Some("https://site.example")
        );
        assert_eq!(streams[1].info_hash.as_deref(), Some("deadbeef"));
        assert_eq!(
            streams[2],
            Stream {
                name: None,
                title: None,
                description: None,
                url: None,
                external_url: None,
                info_hash: None,
                file_idx: None,
                sources: vec![],
                behavior_hints: StreamHints::default()
            }
        );
    }

    #[test]
    fn negative_video_size_is_unknown() {
        let body = r#"{"streams":[{"url":"https://a","name":"4K","behaviorHints":{"videoSize":-1,"filename":"Dune.2021.mkv"}},{"url":"https://b","name":"1080p","behaviorHints":{"videoSize":1234}}]}"#;
        let http = Canned::new(&[("https://addon.example/stream/movie/tt1.json", body)]);
        let streams = fetch_streams(&http, "https://addon.example", "movie", "tt1").unwrap();
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].behavior_hints.video_size, None);
        assert_eq!(
            streams[0].behavior_hints.filename.as_deref(),
            Some("Dune.2021.mkv")
        );
        assert_eq!(streams[1].behavior_hints.video_size, Some(1234));
    }

    #[test]
    fn a_missing_streams_key_is_an_empty_list() {
        let http = Canned::new(&[("https://addon.example/stream/movie/tt1.json", "{}")]);
        assert_eq!(
            fetch_streams(&http, "https://addon.example", "movie", "tt1").unwrap(),
            []
        );
    }

    #[test]
    fn fetch_and_parse_errors_are_reported() {
        let http = Canned::new(&[]);
        assert_eq!(
            fetch_streams(&http, "https://addon.example", "movie", "tt1"),
            Err(ProtocolError::Fetch(FetchError::Status(404)))
        );
        let bad = Canned::new(&[("https://addon.example/stream/movie/tt1.json", "not json")]);
        assert!(matches!(
            fetch_streams(&bad, "https://addon.example", "movie", "tt1"),
            Err(ProtocolError::Parse(_))
        ));
    }
}
