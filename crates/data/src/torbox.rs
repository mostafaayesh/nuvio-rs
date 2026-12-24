//! TorBox API client (`https://api.torbox.app/`) — pure Rust over a small transport seam.
//!
//! Covers the account surface Nuvio needs for direct TorBox support: device sign-in, key
//! validation, cache checks, adding torrents, listing/selecting torrent files, and creating
//! playback links for torrents/usenet/web downloads. The model mirrors the JS client's TorBox
//! calls (`js/data/remote/api/debridApi.js`) so the native app can replace the debrid half of an
//! add-on without losing behaviour.
//!
//! No tokens are logged. The transport is a trait so tests use a canned table and host builds
//! never touch the network.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::http::{FetchError, MAX_BODY_BYTES};
use crate::url::encode_component;

pub const DEFAULT_BASE: &str = "https://api.torbox.app/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
        }
    }
}

/// One HTTP request the client wants sent. `url` is absolute; headers are full `Name: value` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

/// The transport result before JSON decoding. Non-2xx HTTP responses are values, not errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

/// Network seam. `NetTransport` is the default; tests and a future TV-specific client can swap it.
pub trait Transport {
    fn send(&self, request: &Request) -> Result<Response, FetchError>;
}

/// Blocking HTTPS transport over `nuvio_net`'s libcurl wrapper. Bounded body, redirects allowed
/// for the API base (same behaviour as the JS `fetch` default), API deadlines.
#[derive(Debug, Clone, Copy, Default)]
pub struct NetTransport;

impl Transport for NetTransport {
    fn send(&self, request: &Request) -> Result<Response, FetchError> {
        if !nuvio_net::net::global_init() || !nuvio_net::net::available() {
            return Err(FetchError::Transport);
        }
        let headers: Vec<String> = request
            .headers
            .iter()
            .map(|(name, value)| format!("{name}: {value}"))
            .collect();
        let resp = nuvio_net::net::request_result(
            &request.url,
            &headers,
            request.method.as_str(),
            request.body.as_deref(),
            nuvio_net::net::API,
            // API calls carry auth headers; redirects are never followed so those headers can
            // only ever reach api.torbox.app (nuvio_net also refuses caller headers on redirects).
            false,
            Some(MAX_BODY_BYTES),
            None,
        )
        .map_err(|error| match error {
            nuvio_net::net::RequestError::TimedOut => FetchError::TimedOut,
            nuvio_net::net::RequestError::Transport => FetchError::Transport,
        })?;
        let body = String::from_utf8(resp.body).map_err(|_| FetchError::NotText)?;
        Ok(Response {
            status: resp.status,
            body,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TorBoxError {
    Transport(FetchError),
    /// Non-2xx answer with no TorBox envelope (or before parsing it).
    Http {
        status: u16,
        detail: Option<String>,
    },
    /// TorBox answered `success: false` or a non-2xx envelope with a message. `error` is the
    /// machine code (e.g. `NOT_CACHED`, `RATE_LIMIT_EXCEEDED`) when the JSON carried one.
    Api {
        status: u16,
        error: Option<String>,
        detail: Option<String>,
    },
    /// The request needed an API key but the client was built without one.
    MissingApiKey,
    Parse(String),
}

impl std::fmt::Display for TorBoxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(error) => write!(f, "TorBox transport: {error:?}"),
            Self::Http { status, detail } => match detail {
                Some(detail) => write!(f, "TorBox HTTP {status}: {detail}"),
                None => write!(f, "TorBox HTTP {status}"),
            },
            Self::Api {
                status,
                error,
                detail,
            } => {
                write!(f, "TorBox API {status}")?;
                if let Some(error) = error {
                    write!(f, " [{error}]")?;
                }
                if let Some(detail) = detail {
                    write!(f, ": {detail}")?;
                }
                Ok(())
            }
            Self::MissingApiKey => f.write_str("TorBox API key is missing"),
            Self::Parse(message) => write!(f, "TorBox response parse error: {message}"),
        }
    }
}

impl std::error::Error for TorBoxError {}

impl From<FetchError> for TorBoxError {
    fn from(error: FetchError) -> Self {
        Self::Transport(error)
    }
}

// ---------------------------------------------------------------------------------------------
// public response models
// ---------------------------------------------------------------------------------------------

/// `GET v1/api/user/me` data (fields Nuvio displays or uses for plans).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TorBoxUser {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub email: Option<String>,
    /// `0` Free, `1` Essential, `2` Pro, `3` Standard (per the TorBox API docs).
    #[serde(default)]
    pub plan: Option<i64>,
    #[serde(default)]
    pub is_subscribed: Option<bool>,
    #[serde(default)]
    pub premium_expires_at: Option<String>,
    #[serde(default)]
    pub total_downloaded: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceAuthStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub friendly_verification_url: String,
    /// Full URL with the code prefilled when TorBox provides it.
    pub verification_url_complete: Option<String>,
    pub interval_seconds: u64,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceAuthPoll {
    Authorized { access_token: String },
    Pending,
    SlowDown { interval_seconds: Option<u64> },
    Expired,
    Denied,
    Failed { message: Option<String> },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct CachedTorrent {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "signed_size")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TorrentFile {
    #[serde(default, alias = "file_id")]
    pub id: u64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub short_name: Option<String>,
    #[serde(default, deserialize_with = "signed_size")]
    pub size: Option<u64>,
}

/// TorBox reports an unknown size as `-1`; anything negative becomes `None` (known unknown).
fn signed_size<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Option::<i64>::deserialize(deserializer)?;
    Ok(raw.and_then(|value| u64::try_from(value).ok()))
}

/// `null` for a list field means an empty list (TorBox sends `files: null` for items whose files
/// are not known yet, e.g. still downloading / failed items in `/downloads/mylist?files=true`).
fn null_as_empty_list<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// One item from the unified downloads views (`/downloads/mylist`, `/downloads/search`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DownloadItem {
    #[serde(default)]
    pub download_type: String,
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "signed_size")]
    pub size: Option<u64>,
    #[serde(default)]
    pub download_state: Option<String>,
    #[serde(default)]
    pub progress: Option<f64>,
    #[serde(default)]
    pub cached: Option<bool>,
    #[serde(default, deserialize_with = "null_as_empty_list")]
    pub files: Vec<TorrentFile>,
}

impl DownloadItem {
    pub fn item_kind(&self) -> Option<TorBoxItemKind> {
        match self.download_type.to_ascii_lowercase().as_str() {
            "torrent" | "torrents" => Some(TorBoxItemKind::Torrents),
            "usenet" => Some(TorBoxItemKind::Usenet),
            "webdl" | "web_download" | "webdownload" => Some(TorBoxItemKind::WebDownload),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CreatedTorrent {
    #[serde(default)]
    pub torrent_id: Option<u64>,
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default)]
    pub auth_id: Option<String>,
}

impl CreatedTorrent {
    pub fn id(&self) -> Option<u64> {
        self.torrent_id.or(self.id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct TorrentInfo {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub torrent_id: Option<u64>,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "signed_size")]
    pub size: Option<u64>,
    #[serde(default, deserialize_with = "null_as_empty_list")]
    pub files: Vec<TorrentFile>,
}

impl TorrentInfo {
    pub fn id(&self) -> Option<u64> {
        self.torrent_id.or(self.id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TorBoxItemKind {
    Torrents,
    Usenet,
    WebDownload,
}

impl TorBoxItemKind {
    fn requestdl_path(self) -> &'static str {
        match self {
            Self::Torrents => "v1/api/torrents/requestdl",
            Self::Usenet => "v1/api/usenet/requestdl",
            Self::WebDownload => "v1/api/webdl/requestdl",
        }
    }
}

#[derive(Debug, Deserialize)]
struct DeviceAuthData {
    #[serde(default)]
    device_code: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    verification_url: Option<String>,
    #[serde(default)]
    friendly_verification_url: Option<String>,
    #[serde(default)]
    verification_url_complete: Option<String>,
    #[serde(default)]
    interval: Option<f64>,
    #[serde(default)]
    expires_at: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// client
// ---------------------------------------------------------------------------------------------

/// TorBox client. Clone it freely; the API key is owned per client and never printed.
#[derive(Clone)]
pub struct TorBoxClient<T: Transport = NetTransport> {
    base: String,
    transport: T,
    api_key: Option<String>,
}

impl<Tr: Transport> std::fmt::Debug for TorBoxClient<Tr> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TorBoxClient")
            .field("base", &self.base)
            .field("has_api_key", &self.api_key.is_some())
            .finish_non_exhaustive()
    }
}

impl<Tr: Transport> TorBoxClient<Tr> {
    pub fn new(base: impl Into<String>, transport: Tr) -> Self {
        let mut base = base.into();
        if !base.ends_with('/') {
            base.push('/');
        }
        Self {
            base,
            transport,
            api_key: None,
        }
    }

    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        let key = api_key.into();
        let key = key.trim();
        self.api_key = (!key.is_empty()).then(|| key.to_owned());
        self
    }

    pub fn set_api_key(&mut self, api_key: Option<String>) {
        self.api_key = api_key
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty());
    }

    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path.trim_start_matches('/'))
    }

    fn send(
        &self,
        method: Method,
        path: &str,
        mut headers: Vec<(String, String)>,
        body: Option<Vec<u8>>,
    ) -> Result<Response, TorBoxError> {
        let request = Request {
            method,
            url: self.url(path),
            headers: if headers.is_empty() {
                Vec::new()
            } else {
                std::mem::take(&mut headers)
            },
            body,
        };
        Ok(self.transport.send(&request)?)
    }

    fn auth_headers(&self) -> Result<Vec<(String, String)>, TorBoxError> {
        let key = self.api_key.as_deref().ok_or(TorBoxError::MissingApiKey)?;
        Ok(vec![("Authorization".into(), format!("Bearer {key}"))])
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, TorBoxError> {
        let headers = self.auth_headers()?;
        let response = self.send(Method::Get, path, headers, None)?;
        decode_data(response)
    }

    fn post_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Result<T, TorBoxError> {
        let response = self.send(Method::Post, path, headers, Some(body))?;
        decode_data(response)
    }

    // -- device sign-in / account ------------------------------------------------------------

    /// Begin TorBox's device-code sign-in. The user opens `verification_url` and enters
    /// `user_code`; then poll [`Self::poll_device_auth`] with `device_code`.
    pub fn start_device_auth(&self, app_name: &str) -> Result<DeviceAuthStart, TorBoxError> {
        let path = format!(
            "v1/api/user/auth/device/start?app={}",
            encode_component(app_name)
        );
        let response = self.send(Method::Get, &path, Vec::new(), None)?;
        let data: DeviceAuthData = decode_data(response)?;
        let device_code = data
            .device_code
            .filter(|v| !v.is_empty())
            .ok_or_else(|| TorBoxError::Parse("device_code missing".into()))?;
        let user_code = data
            .code
            .filter(|v| !v.is_empty())
            .ok_or_else(|| TorBoxError::Parse("user code missing".into()))?;
        let verification_url = data
            .verification_url
            .filter(|v| !v.is_empty())
            .ok_or_else(|| TorBoxError::Parse("verification_url missing".into()))?;
        let friendly_verification_url = data
            .friendly_verification_url
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| verification_url.clone());
        Ok(DeviceAuthStart {
            device_code,
            user_code,
            verification_url,
            friendly_verification_url,
            verification_url_complete: data.verification_url_complete.filter(|v| !v.is_empty()),
            interval_seconds: data.interval.unwrap_or(5.0).max(1.0).trunc() as u64,
            expires_at: data.expires_at,
        })
    }

    /// One poll of the device-token endpoint. `Authorized` carries the API key (`access_token`).
    /// Transport failures stay `Err`: a poll that never reached the provider says nothing about
    /// whether the code was approved.
    pub fn poll_device_auth(&self, device_code: &str) -> Result<DeviceAuthPoll, TorBoxError> {
        let body = json!({ "device_code": device_code.trim() }).to_string();
        let headers = vec![("Content-Type".into(), "application/json".into())];
        let response =
            self.post_raw("v1/api/user/auth/device/token", headers, body.into_bytes())?;
        Ok(parse_device_token(&response))
    }

    fn post_raw(
        &self,
        path: &str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Result<Response, TorBoxError> {
        self.send(Method::Post, path, headers, Some(body))
    }

    /// `GET v1/api/user/me`: validates the key and returns the account summary.
    pub fn me(&self) -> Result<TorBoxUser, TorBoxError> {
        self.get_json("v1/api/user/me")
    }

    /// Validates a candidate key without replacing this client's key.
    pub fn validate_api_key(&self, api_key: &str) -> Result<TorBoxUser, TorBoxError> {
        let key = api_key.trim();
        if key.is_empty() {
            return Err(TorBoxError::MissingApiKey);
        }
        let headers = vec![("Authorization".into(), format!("Bearer {key}"))];
        let response = self.send(Method::Get, "v1/api/user/me", headers, None)?;
        decode_data(response)
    }

    // -- cache / torrents --------------------------------------------------------------------

    /// `checkcached?format=object`: keys are normalised to lowercase. The API accepts bare hashes.
    pub fn check_cached(
        &self,
        hashes: &[&str],
    ) -> Result<BTreeMap<String, CachedTorrent>, TorBoxError> {
        let normalized: Vec<String> = hashes
            .iter()
            .map(|hash| hash.trim().to_lowercase())
            .filter(|hash| !hash.is_empty())
            .collect();
        if normalized.is_empty() {
            return Ok(BTreeMap::new());
        }
        let headers = {
            let mut headers = self.auth_headers()?;
            headers.push(("Content-Type".into(), "application/json".into()));
            headers
        };
        let body = json!({ "hashes": normalized }).to_string().into_bytes();
        let value: BTreeMap<String, Value> =
            self.post_json("v1/api/torrents/checkcached?format=object", headers, body)?;
        Ok(normalize_cached(value))
    }

    /// `createtorrent`: starts a torrent from a magnet (only cached ones when `add_only_if_cached`).
    /// A 409 means "not cached" when only-cached was requested.
    pub fn create_torrent(
        &self,
        magnet: &str,
        add_only_if_cached: bool,
    ) -> Result<CreatedTorrent, TorBoxError> {
        let mut headers = self.auth_headers()?;
        let (content_type, body) = multipart_form(&[
            ("magnet", magnet),
            (
                "add_only_if_cached",
                if add_only_if_cached { "true" } else { "false" },
            ),
            ("allow_zip", "false"),
        ]);
        headers.push(("Content-Type".into(), content_type));
        self.post_json("v1/api/torrents/createtorrent", headers, body)
    }

    /// `mylist?id=...&bypass_cache=true`: metadata + files for one torrent (or all when `id` is
    /// `None`, which answers an array on TorBox).
    pub fn get_torrent(&self, torrent_id: Option<u64>) -> Result<TorrentInfo, TorBoxError> {
        let mut path = "v1/api/torrents/mylist?bypass_cache=true".to_owned();
        if let Some(id) = torrent_id {
            path = format!("v1/api/torrents/mylist?id={id}&bypass_cache=true");
        }
        self.get_json(&path)
    }

    /// `mylist`: the user's cloud torrents (an array on TorBox).
    pub fn list_torrents(&self) -> Result<Vec<TorrentInfo>, TorBoxError> {
        self.get_json("v1/api/torrents/mylist?bypass_cache=true")
    }

    /// Unified cloud list: torrents, usenet and web downloads, newest first, with files.
    pub fn list_downloads(&self) -> Result<Vec<DownloadItem>, TorBoxError> {
        self.get_json("v1/api/downloads/mylist?limit=1000")
    }

    /// Search the user's own TorBox downloads by name and file name. Empty queries return `[]`
    /// without a network request.
    pub fn search_downloads(&self, query: &str) -> Result<Vec<DownloadItem>, TorBoxError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        self.get_json(&format!(
            "v1/api/downloads/search?query={}&limit=1000",
            encode_component(query)
        ))
    }

    /// `requestdl`: a playable URL for `torrent_id` (and optionally one `file_id`).
    /// Both the bearer header and the `token` query are sent, matching the JS client.
    pub fn request_download_link(
        &self,
        torrent_id: u64,
        file_id: Option<u64>,
    ) -> Result<String, TorBoxError> {
        self.request_item_download_link(TorBoxItemKind::Torrents, torrent_id, file_id)
    }

    /// The file list of one cloud item, fetched on demand for streaming (the library list omits
    /// files to keep its response and memory footprint small).
    pub fn get_item_files(
        &self,
        kind: TorBoxItemKind,
        id: u64,
    ) -> Result<Vec<TorrentFile>, TorBoxError> {
        if kind == TorBoxItemKind::Torrents {
            return Ok(self.get_torrent(Some(id))?.files);
        }
        let path = match kind {
            TorBoxItemKind::Usenet => format!("v1/api/usenet/mylist?id={id}"),
            TorBoxItemKind::WebDownload => format!("v1/api/webdl/mylist?id={id}"),
            TorBoxItemKind::Torrents => unreachable!(),
        };
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OneOrMany {
            One(Box<TorrentInfo>),
            Many(Vec<TorrentInfo>),
        }
        let parsed: OneOrMany = self.get_json(&path)?;
        Ok(match parsed {
            OneOrMany::One(info) => info.files,
            OneOrMany::Many(mut list) => list.pop().map(|info| info.files).unwrap_or_default(),
        })
    }

    /// Playback link for any TorBox library item type (torrent, usenet, web download).
    pub fn request_item_download_link(
        &self,
        kind: TorBoxItemKind,
        item_id: u64,
        file_id: Option<u64>,
    ) -> Result<String, TorBoxError> {
        let key = self.api_key.as_deref().ok_or(TorBoxError::MissingApiKey)?;
        let id_param = match kind {
            TorBoxItemKind::Torrents => "torrent_id",
            TorBoxItemKind::Usenet => "usenet_id",
            TorBoxItemKind::WebDownload => "web_id",
        };
        let mut path = format!(
            "{}?token={}&{}={item_id}&zip_link=false&redirect=false&append_name=false",
            kind.requestdl_path(),
            encode_component(key),
            id_param
        );
        if let Some(file_id) = file_id {
            path.push_str(&format!("&file_id={file_id}"));
        }
        self.get_json(&path)
    }

    /// Remove an item from the TorBox cloud (`control*` POST endpoints).
    pub fn delete_item(&self, kind: TorBoxItemKind, item_id: u64) -> Result<(), TorBoxError> {
        let (path, id_key) = match kind {
            TorBoxItemKind::Torrents => ("v1/api/torrents/controltorrent", "torrent_id"),
            TorBoxItemKind::Usenet => ("v1/api/usenet/controlusenetdownload", "usenet_id"),
            TorBoxItemKind::WebDownload => ("v1/api/webdl/controlwebdownload", "webdl_id"),
        };
        let mut headers = self.auth_headers()?;
        headers.push(("Content-Type".into(), "application/json".into()));
        let body = json!({ id_key: item_id, "operation": "delete", "all": false })
            .to_string()
            .into_bytes();
        let _: Value = self.post_json(path, headers, body)?;
        Ok(())
    }
}

impl TorBoxClient<NetTransport> {
    /// The default client against `https://api.torbox.app/`.
    pub fn net(api_key: Option<&str>) -> Self {
        let mut client = Self::new(DEFAULT_BASE, NetTransport);
        if let Some(key) = api_key {
            client = client.with_api_key(key);
        }
        client
    }
}

// ---------------------------------------------------------------------------------------------
// parsing helpers
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    #[serde(default = "default_true")]
    success: bool,
    data: Option<T>,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    error: Option<Value>,
    #[serde(default)]
    message: Option<String>,
}

fn default_true() -> bool {
    true
}

fn error_text(envelope: &Envelope<Value>) -> (Option<String>, Option<String>) {
    let detail = envelope
        .detail
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| envelope.message.as_ref().filter(|s| !s.trim().is_empty()))
        .map(|s| s.trim().to_owned());
    let error = envelope.error.as_ref().and_then(|value| match value {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Value::Null => None,
        other => Some(other.to_string()),
    });
    (error, detail)
}

fn decode_data<T: for<'de> Deserialize<'de>>(response: Response) -> Result<T, TorBoxError> {
    let bytes = response.body.as_bytes();
    let envelope: Envelope<T> = match serde_json::from_slice(bytes) {
        Ok(envelope) => envelope,
        Err(error) => {
            return if (200..300).contains(&response.status) {
                Err(TorBoxError::Parse(error.to_string()))
            } else {
                Err(TorBoxError::Http {
                    status: response.status,
                    detail: None,
                })
            }
        }
    };
    if !envelope.success || !(200..300).contains(&response.status) {
        let (error, detail) = error_text(&Envelope {
            success: envelope.success,
            data: None,
            detail: envelope.detail,
            error: envelope.error,
            message: envelope.message,
        });
        return Err(TorBoxError::Api {
            status: response.status,
            error,
            detail,
        });
    }
    envelope
        .data
        .ok_or_else(|| TorBoxError::Parse("successful response has no data".into()))
}

fn normalize_cached(value: BTreeMap<String, Value>) -> BTreeMap<String, CachedTorrent> {
    let mut out = BTreeMap::new();
    for (hash, item) in value {
        let hash = hash.trim().to_lowercase();
        if hash.is_empty() {
            continue;
        }
        let parsed = match item {
            Value::Object(map) => CachedTorrent {
                name: map.get("name").and_then(Value::as_str).map(str::to_owned),
                size: map.get("size").and_then(Value::as_u64),
            },
            Value::Null => CachedTorrent::default(),
            other => CachedTorrent {
                name: other.as_str().map(str::to_owned),
                size: other.as_u64(),
            },
        };
        out.insert(hash, parsed);
    }
    out
}

fn parse_device_token(response: &Response) -> DeviceAuthPoll {
    let value: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let access_token = value
        .get("data")
        .and_then(|data| data.get("access_token"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let success = value
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if (200..300).contains(&response.status) && success && !access_token.is_empty() {
        return DeviceAuthPoll::Authorized { access_token };
    }

    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let message = [
        text("error"),
        text("error_description"),
        text("detail"),
        text("message"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let lower = message.to_ascii_lowercase();
    let error = text("error").unwrap_or_default().to_ascii_lowercase();
    if error == "slow_down" {
        return DeviceAuthPoll::SlowDown {
            interval_seconds: value.get("interval").and_then(Value::as_u64),
        };
    }
    if error == "expired_token" || lower.contains("expired") {
        return DeviceAuthPoll::Expired;
    }
    if error == "access_denied" || lower.contains("denied") {
        return DeviceAuthPoll::Denied;
    }
    if error == "invalid_grant"
        || lower.contains("invalid")
        || lower.contains("not found")
        || lower.contains("revoked")
    {
        return DeviceAuthPoll::Failed {
            message: (!message.is_empty()).then_some(message),
        };
    }
    if matches!(response.status, 404 | 409 | 425)
        || lower.contains("pending")
        || lower.contains("not authorized")
        || lower.contains("not been used")
        || lower.contains("not used yet")
        || lower.contains("scan the code")
    {
        return DeviceAuthPoll::Pending;
    }
    DeviceAuthPoll::Failed {
        message: (!message.is_empty()).then_some(message),
    }
}

fn multipart_form(fields: &[(&str, &str)]) -> (String, Vec<u8>) {
    // Fixed boundary; fields are static names and values from the client, so it cannot collide
    // with user data in any harmful way, and the request is rebuilt for every call.
    const BOUNDARY: &str = "----nuvio-torbox-form-boundary";
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={BOUNDARY}"), body)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;

    /// Canned transport: answers in order and records every request the client sent.
    struct Fake {
        replies: RefCell<VecDeque<Result<Response, FetchError>>>,
        seen: RefCell<Vec<Request>>,
    }

    impl Fake {
        fn new(replies: Vec<Result<Response, FetchError>>) -> Self {
            Self {
                replies: RefCell::new(replies.into()),
                seen: RefCell::new(Vec::new()),
            }
        }
        fn seen(&self) -> std::cell::Ref<'_, Vec<Request>> {
            self.seen.borrow()
        }
    }

    #[derive(Clone, Copy)]
    struct FakeTransport(&'static Fake);

    impl Transport for FakeTransport {
        fn send(&self, request: &Request) -> Result<Response, FetchError> {
            self.0.seen.borrow_mut().push(request.clone());
            self.0
                .replies
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err(FetchError::Transport))
        }
    }

    fn ok(body: &str) -> Result<Response, FetchError> {
        Ok(Response {
            status: 200,
            body: body.to_owned(),
        })
    }

    fn make(
        replies: Vec<Result<Response, FetchError>>,
    ) -> (TorBoxClient<FakeTransport>, &'static Fake) {
        let fake: &'static Fake = Box::leak(Box::new(Fake::new(replies)));
        let client =
            TorBoxClient::new("https://api.torbox.app", FakeTransport(fake)).with_api_key("KEY");
        (client, fake)
    }

    #[test]
    fn start_device_auth_parses_fields_and_queries_app() {
        let (client, fake) = make(vec![ok(
            r#"{"success":true,"data":{"device_code":"dev-1","code":"ABCD-EFGH","verification_url":"https://torbox.app/device","friendly_verification_url":"https://torbox.app/device?code=ABCD-EFGH","interval":7,"expires_at":"2026-12-24T00:00:00Z"}}"#,
        )]);
        let start = client.start_device_auth("Nuvio").unwrap();
        assert_eq!(start.device_code, "dev-1");
        assert_eq!(start.user_code, "ABCD-EFGH");
        assert_eq!(start.verification_url, "https://torbox.app/device");
        assert_eq!(
            start.friendly_verification_url,
            "https://torbox.app/device?code=ABCD-EFGH"
        );
        assert_eq!(start.interval_seconds, 7);
        assert_eq!(start.expires_at.as_deref(), Some("2026-12-24T00:00:00Z"));
        let seen = fake.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, Method::Get);
        assert_eq!(
            seen[0].url,
            "https://api.torbox.app/v1/api/user/auth/device/start?app=Nuvio"
        );
        assert!(seen[0].headers.is_empty());
    }

    #[test]
    fn poll_device_auth_maps_authorized_pending_slow_down_expired_and_denied() {
        let (client, fake) = make(vec![
            ok(r#"{"success":true,"data":{"access_token":"SECRET"}}"#),
            ok(r#"{"success":false,"error":"pending","detail":"authorization pending"}"#),
            Ok(Response {
                status: 400,
                body: r#"{"error":"slow_down","interval":10}"#.into(),
            }),
            ok(r#"{"error":"expired_token"}"#),
            ok(r#"{"error":"access_denied"}"#),
            ok(r#"{"error":"invalid_grant","detail":"revoked"}"#),
        ]);
        assert_eq!(
            client.poll_device_auth("dev-1").unwrap(),
            DeviceAuthPoll::Authorized {
                access_token: "SECRET".into()
            }
        );
        assert_eq!(
            client.poll_device_auth("dev-1").unwrap(),
            DeviceAuthPoll::Pending
        );
        assert_eq!(
            client.poll_device_auth("dev-1").unwrap(),
            DeviceAuthPoll::SlowDown {
                interval_seconds: Some(10)
            }
        );
        assert_eq!(
            client.poll_device_auth("dev-1").unwrap(),
            DeviceAuthPoll::Expired
        );
        assert_eq!(
            client.poll_device_auth("dev-1").unwrap(),
            DeviceAuthPoll::Denied
        );
        assert_eq!(
            client.poll_device_auth("dev-1").unwrap(),
            DeviceAuthPoll::Failed {
                message: Some("invalid_grant revoked".into())
            }
        );
        let seen = fake.seen();
        assert_eq!(seen[0].method, Method::Post);
        assert_eq!(
            seen[0].url,
            "https://api.torbox.app/v1/api/user/auth/device/token"
        );
        assert_eq!(
            seen[0].headers,
            vec![("Content-Type".to_owned(), "application/json".to_owned())]
        );
        assert_eq!(
            String::from_utf8(seen[0].body.clone().unwrap()).unwrap(),
            r#"{"device_code":"dev-1"}"#
        );
    }

    #[test]
    fn me_sends_bearer_and_validates_a_candidate_key() {
        let (client, fake) = make(vec![
            ok(
                r#"{"success":true,"data":{"id":42,"email":"a@b.c","plan":2,"is_subscribed":true,"premium_expires_at":"2027-01-01T00:00:00Z"}}"#,
            ),
            ok(
                r#"{"success":true,"data":{"id":7,"email":"x@y.z","plan":0,"is_subscribed":false}}"#,
            ),
        ]);
        let user = client.me().unwrap();
        assert_eq!(user.id, Some(42));
        assert_eq!(user.email.as_deref(), Some("a@b.c"));
        assert_eq!(user.plan, Some(2));
        assert_eq!(user.is_subscribed, Some(true));
        assert_eq!(
            user.premium_expires_at.as_deref(),
            Some("2027-01-01T00:00:00Z")
        );
        let candidate = client.validate_api_key("OTHER").unwrap();
        assert_eq!(candidate.id, Some(7));
        assert_eq!(candidate.plan, Some(0));
        let seen = fake.seen();
        assert_eq!(
            seen[0].headers,
            vec![("Authorization".to_owned(), "Bearer KEY".to_owned())]
        );
        assert_eq!(
            seen[1].headers,
            vec![("Authorization".to_owned(), "Bearer OTHER".to_owned())]
        );
    }

    #[test]
    fn missing_api_key_is_an_error_before_any_request() {
        let fake: &'static Fake = Box::leak(Box::new(Fake::new(vec![])));
        let client = TorBoxClient::new("https://api.torbox.app", FakeTransport(fake));
        assert_eq!(client.me(), Err(TorBoxError::MissingApiKey));
        assert!(fake.seen().is_empty());
    }

    #[test]
    fn check_cached_normalizes_hashes_and_parses_entries() {
        let (client, fake) = make(vec![ok(
            r#"{"success":true,"data":{"ABCDEF":{"name":"Movie","size":12345},"empty":null}}"#,
        )]);
        let cached = client.check_cached(&[" ABCDEF ", "", "deadbeef"]).unwrap();
        assert_eq!(cached.len(), 2);
        assert_eq!(
            cached.get("abcdef"),
            Some(&CachedTorrent {
                name: Some("Movie".into()),
                size: Some(12345)
            })
        );
        assert_eq!(cached.get("empty"), Some(&CachedTorrent::default()));
        let seen = fake.seen();
        assert_eq!(seen[0].method, Method::Post);
        assert_eq!(
            seen[0].url,
            "https://api.torbox.app/v1/api/torrents/checkcached?format=object"
        );
        assert_eq!(
            seen[0].headers,
            vec![
                ("Authorization".to_owned(), "Bearer KEY".to_owned()),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ]
        );
        assert_eq!(
            String::from_utf8(seen[0].body.clone().unwrap()).unwrap(),
            r#"{"hashes":["abcdef","deadbeef"]}"#
        );
    }

    #[test]
    fn check_cached_with_no_hashes_is_empty_without_network() {
        let (client, fake) = make(vec![]);
        assert!(client.check_cached(&[" "]).unwrap().is_empty());
        assert!(fake.seen().is_empty());
    }

    #[test]
    fn create_torrent_sends_multipart_and_reads_the_id() {
        let (client, fake) = make(vec![ok(
            r#"{"success":true,"data":{"torrent_id":99,"hash":"abc","auth_id":"auth-1"}}"#,
        )]);
        let created = client
            .create_torrent("magnet:?xt=urn:btih:ABC", true)
            .unwrap();
        assert_eq!(created.id(), Some(99));
        assert_eq!(created.hash.as_deref(), Some("abc"));
        assert_eq!(created.auth_id.as_deref(), Some("auth-1"));
        let seen = fake.seen();
        assert_eq!(seen[0].method, Method::Post);
        assert_eq!(
            seen[0].url,
            "https://api.torbox.app/v1/api/torrents/createtorrent"
        );
        assert_eq!(
            seen[0].headers[0],
            ("Authorization".to_owned(), "Bearer KEY".to_owned())
        );
        assert!(seen[0].headers[1].0 == "Content-Type");
        assert!(seen[0].headers[1]
            .1
            .starts_with("multipart/form-data; boundary="));
        let body = String::from_utf8(seen[0].body.clone().unwrap()).unwrap();
        assert!(body.contains("name=\"magnet\"\r\n\r\nmagnet:?xt=urn:btih:ABC\r\n"));
        assert!(body.contains("name=\"add_only_if_cached\"\r\n\r\ntrue\r\n"));
        assert!(body.contains("name=\"allow_zip\"\r\n\r\nfalse\r\n"));
    }

    #[test]
    fn create_torrent_409_is_an_api_error_with_detail() {
        let (client, _) = make(vec![Ok(Response {
            status: 409,
            body: r#"{"success":false,"error":"NOT_CACHED","detail":"Torrent is not cached"}"#
                .into(),
        })]);
        assert_eq!(
            client.create_torrent("magnet:?x", true),
            Err(TorBoxError::Api {
                status: 409,
                error: Some("NOT_CACHED".into()),
                detail: Some("Torrent is not cached".into()),
            })
        );
    }

    #[test]
    fn get_torrent_lists_files_and_accepts_id_alias() {
        let (client, fake) = make(vec![ok(
            r#"{"success":true,"data":{"id":99,"name":"Example","files":[{"id":1,"name":"Movie.mkv","short_name":"Movie.mkv","size":1000},{"id":2,"size":2000}]}}"#,
        )]);
        let info = client.get_torrent(Some(99)).unwrap();
        assert_eq!(info.id(), Some(99));
        assert_eq!(info.files.len(), 2);
        assert_eq!(info.files[0].name.as_deref(), Some("Movie.mkv"));
        assert_eq!(info.files[1].short_name, None);
        assert_eq!(
            fake.seen()[0].url,
            "https://api.torbox.app/v1/api/torrents/mylist?id=99&bypass_cache=true"
        );
    }

    #[test]
    fn request_download_link_sends_token_query_and_bearer_and_returns_url() {
        let (client, fake) = make(vec![ok(
            r#"{"success":true,"data":"https://cdn.torbox.app/file?token=play"}"#,
        )]);
        let url = client.request_download_link(99, Some(1)).unwrap();
        assert_eq!(url, "https://cdn.torbox.app/file?token=play");
        let seen = fake.seen();
        assert_eq!(
            seen[0].headers,
            vec![("Authorization".to_owned(), "Bearer KEY".to_owned())]
        );
        assert_eq!(
            seen[0].url,
            "https://api.torbox.app/v1/api/torrents/requestdl?token=KEY&torrent_id=99&zip_link=false&redirect=false&append_name=false&file_id=1"
        );
    }

    #[test]
    fn usenet_and_webdl_download_links_use_their_own_endpoints() {
        let (client, fake) = make(vec![
            ok(r#"{"success":true,"data":"https://cdn/u"}"#),
            ok(r#"{"success":true,"data":"https://cdn/w"}"#),
        ]);
        assert_eq!(
            client
                .request_item_download_link(TorBoxItemKind::Usenet, 5, Some(2))
                .unwrap(),
            "https://cdn/u"
        );
        assert_eq!(
            client
                .request_item_download_link(TorBoxItemKind::WebDownload, 6, None)
                .unwrap(),
            "https://cdn/w"
        );
        let seen = fake.seen();
        assert_eq!(
            seen[0].url,
            "https://api.torbox.app/v1/api/usenet/requestdl?token=KEY&usenet_id=5&zip_link=false&redirect=false&append_name=false&file_id=2"
        );
        assert_eq!(
            seen[1].url,
            "https://api.torbox.app/v1/api/webdl/requestdl?token=KEY&web_id=6&zip_link=false&redirect=false&append_name=false"
        );
    }

    #[test]
    fn error_envelopes_and_transport_failures_are_distinct() {
        let (client, _) = make(vec![
            ok(r#"{"success":false,"error":"BAD","detail":"Invalid token"}"#),
            Err(FetchError::TimedOut),
            Ok(Response {
                status: 502,
                body: "<html>bad gateway</html>".into(),
            }),
            ok(r#"{"success":true,"data":{}}"#),
        ]);
        assert_eq!(
            client.me(),
            Err(TorBoxError::Api {
                status: 200,
                error: Some("BAD".into()),
                detail: Some("Invalid token".into()),
            })
        );
        assert_eq!(
            client.me(),
            Err(TorBoxError::Transport(FetchError::TimedOut))
        );
        assert_eq!(
            client.me(),
            Err(TorBoxError::Http {
                status: 502,
                detail: None
            })
        );
        // `data: {}` is a valid (empty) user, not a parse failure.
        let user = client.me().unwrap();
        assert_eq!(user.id, None);
        assert_eq!(user.email, None);
        assert_eq!(user.plan, None);
    }

    #[test]
    fn list_downloads_reads_the_unified_array_with_files() {
        let (client, fake) = make(vec![ok(r#"{"success":true,"data":[
                {"download_type":"torrent","id":812,"name":"Movie.2024.2160p","size":999,"download_state":"completed","progress":1.0,"cached":true,
                 "files":[{"id":2,"name":"movie.mkv","short_name":"movie.mkv","size":999}]},
                {"download_type":"webdl","id":31,"name":"Web clip","size":10,"download_state":"downloading","progress":0.5,"files":[{"file_id":7,"name":"clip.mp4"}]},
                {"download_type":"usenet","id":77,"name":"Usenet","files":[]}
            ]}"#)]);
        let items = client.list_downloads().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].item_kind(), Some(TorBoxItemKind::Torrents));
        assert_eq!(items[0].files[0].id, 2);
        assert_eq!(items[1].item_kind(), Some(TorBoxItemKind::WebDownload));
        assert_eq!(items[1].files[0].id, 7);
        assert_eq!(items[2].item_kind(), Some(TorBoxItemKind::Usenet));
        assert_eq!(
            fake.seen()[0].url,
            "https://api.torbox.app/v1/api/downloads/mylist?limit=1000"
        );
    }

    #[test]
    fn list_downloads_treats_null_files_as_empty() {
        let (client, _) = make(vec![ok(r#"{"success":true,"data":[
                {"download_type":"webdl","id":31,"name":"Pending","files":null},
                {"download_type":"torrent","id":812,"name":"Ready","files":[{"id":0,"name":"movie.mkv"}]}
            ]}"#)]);
        let items = client.list_downloads().unwrap();
        assert!(items[0].files.is_empty());
        assert_eq!(items[1].files.len(), 1);
    }

    #[test]
    fn get_item_files_fetches_the_item_on_demand() {
        let (client, fake) = make(vec![
            ok(r#"{"success":true,"data":{"id":7,"files":[{"id":1,"name":"a.mp4"}]}}"#),
            ok(r#"{"success":true,"data":[{"id":9,"files":[{"id":3,"name":"b.mkv"}]}]}"#),
        ]);
        let torrent = client.get_item_files(TorBoxItemKind::Torrents, 7).unwrap();
        assert_eq!(torrent.len(), 1);
        assert_eq!(
            fake.seen()[0].url,
            "https://api.torbox.app/v1/api/torrents/mylist?id=7&bypass_cache=true"
        );
        let web = client
            .get_item_files(TorBoxItemKind::WebDownload, 9)
            .unwrap();
        assert_eq!(web[0].id, 3);
        assert_eq!(
            fake.seen()[1].url,
            "https://api.torbox.app/v1/api/webdl/mylist?id=9"
        );
    }

    #[test]
    fn negative_sizes_become_none() {
        let (client, _) = make(vec![ok(r#"{"success":true,"data":[
                {"download_type":"torrent","id":812,"name":"Failed","size":-1,"files":null}
            ]}"#)]);
        let items = client.list_downloads().unwrap();
        assert_eq!(items[0].size, None);
    }

    #[test]
    fn search_downloads_encodes_the_query_and_skips_empty_queries() {
        let (client, fake) = make(vec![ok(
            r#"{"success":true,"data":[{"download_type":"torrent","id":1,"name":"Match"}]}"#,
        )]);
        assert!(client.search_downloads("   ").unwrap().is_empty());
        assert!(fake.seen().is_empty());
        let items = client.search_downloads("big buck & bunny").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, 1);
        assert_eq!(
            fake.seen()[0].url,
            "https://api.torbox.app/v1/api/downloads/search?query=big%20buck%20%26%20bunny&limit=1000"
        );
    }

    #[test]
    fn delete_item_posts_the_control_operation() {
        let (client, fake) = make(vec![ok(r#"{"success":true,"data":{}}"#)]);
        client.delete_item(TorBoxItemKind::Torrents, 9).unwrap();
        let seen = fake.seen();
        assert_eq!(seen[0].method, Method::Post);
        assert_eq!(
            seen[0].url,
            "https://api.torbox.app/v1/api/torrents/controltorrent"
        );
        assert_eq!(
            String::from_utf8(seen[0].body.clone().unwrap()).unwrap(),
            r#"{"all":false,"operation":"delete","torrent_id":9}"#
        );
    }
}
