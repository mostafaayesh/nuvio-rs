//! The transport seam. The app crate implements [`Http`] against the device's own client when it
//! needs to; [`NetHttp`] is the default, a body-bounded GET through `nuvio_net`.

/// The largest body the default transport reads. A catalog page is tens of kilobytes; the bound
/// stops a hostile addon from filling memory.
pub const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    /// The server answered with a non-2xx status.
    Status(u16),
    /// The body was not UTF-8.
    NotText,
    /// The body was over [`MAX_BODY_BYTES`].
    TooLarge,
    TimedOut,
    Transport,
}

/// A GET returning the body as text. Redirects, TLS and headers belong to the implementation.
pub trait Http {
    fn get(&self, url: &str) -> Result<String, FetchError>;
}

/// The default transport: a redirect-following GET over `nuvio_net`. A plaintext `http://` start
/// is allowed and may upgrade to TLS on redirect (`nuvio_net`'s `allowed_redirect_protocols`);
/// an `https://` start stays TLS-only.
#[derive(Debug, Clone, Copy, Default)]
pub struct NetHttp;

impl Http for NetHttp {
    fn get(&self, url: &str) -> Result<String, FetchError> {
        if !nuvio_net::net::global_init() || !nuvio_net::net::available() {
            return Err(FetchError::Transport);
        }
        let resp =
            nuvio_net::net::https_get_public_bounded(url, MAX_BODY_BYTES).map_err(|failure| {
                if failure.too_large() {
                    FetchError::TooLarge
                } else if failure.cause == nuvio_net::net::RequestError::TimedOut {
                    FetchError::TimedOut
                } else {
                    FetchError::Transport
                }
            })?;
        if !resp.ok() {
            return Err(FetchError::Status(resp.status));
        }
        String::from_utf8(resp.body).map_err(|_| FetchError::NotText)
    }
}
