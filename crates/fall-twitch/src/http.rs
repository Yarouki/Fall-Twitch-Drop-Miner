//! The HTTP client and the headers every Twitch request carries.

use std::error::Error as _;

use fall_model::{AccessToken, FallError, Result};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::header::HeaderValue;

use crate::consts::{
    ACCEPT_LANGUAGE, CLIENT_ID, CONNECT_TIMEOUT, MAX_IDLE_PER_HOST, MAX_REDIRECTS, REQUEST_TIMEOUT, TCP_KEEPALIVE,
    TWITCH_DOMAINS, USER_AGENT,
};

/// Bytes [`query_escape`] keeps as they are: letters, digits and `-_.~`.
const QUERY_ESCAPE: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

/// Headers shared by GQL, usher, segment and revoke requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommonHeaders {
    /// 16 lowercase hex characters, new for every client.
    pub session_id: String,
    pub device_id: String,
}

impl CommonHeaders {
    /// Fresh headers with a new session ID.
    pub fn new(device_id: String) -> Self {
        Self { session_id: new_session_id(), device_id }
    }

    /// Adds `User-Agent`, `Client-Id`, `Client-Session-Id`, `X-Device-Id` and
    /// `Accept-Language`. Validate does not use this.
    pub fn apply(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header("Client-Id", CLIENT_ID)
            .header("Client-Session-Id", &self.session_id)
            .header("X-Device-Id", &self.device_id)
            .header(reqwest::header::ACCEPT_LANGUAGE, ACCEPT_LANGUAGE)
    }
}

/// 8 random bytes as 16 lowercase hex characters.
pub fn new_session_id() -> String {
    format!("{:016x}", rand::random::<u64>())
}

/// Builds the client with the timeouts and limits of `consts`. reqwest takes the system proxy
/// from the environment and the Windows settings, so Fall has no proxy setting of its own.
pub fn build_http_client() -> Result<reqwest::Client> {
    client_builder().build().map_err(transport_error)
}

/// The builder behind [`build_http_client`]. Against a local server, add `no_proxy`: a proxy set
/// on the computer would sit between the two.
pub(crate) fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .tcp_keepalive(TCP_KEEPALIVE)
        .pool_max_idle_per_host(MAX_IDLE_PER_HOST)
        // The client headers carry the device ID, and the beacon POST carries the user ID, so a
        // redirect may lead only to another Twitch address.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < MAX_REDIRECTS && is_twitch_https(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
}

/// An `https://` address on the default port whose host is a name under one of
/// `TWITCH_DOMAINS`. An IP address never passes.
pub(crate) fn is_twitch_https(url: &url::Url) -> bool {
    let Some(url::Host::Domain(host)) = url.host() else { return false };
    let host = host.to_ascii_lowercase();
    let host = host.trim_end_matches('.');
    url.scheme() == "https"
        && url.port().is_none()
        && TWITCH_DOMAINS.iter().any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// `OAuth <token>`, marked sensitive so no debug print or trace of the request shows it.
pub(crate) fn oauth_header(token: &AccessToken) -> Result<HeaderValue> {
    let mut value = HeaderValue::from_str(&format!("OAuth {}", token.expose()))
        .map_err(|_| FallError::InvalidToken("the token holds characters a request cannot carry".into()))?;
    value.set_sensitive(true);
    Ok(value)
}

/// Maps a reqwest error to `FallError::Transport` or `FallError::Timeout` after
/// `without_url()`: the usher URL carries the playback token in its query, and every error
/// text can reach the UI and the log. Use this for every reqwest error in the crate.
pub fn transport_error(error: reqwest::Error) -> FallError {
    let error = error.without_url();
    let is_timeout = error.is_timeout();
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    if is_timeout { FallError::Timeout(text) } else { FallError::Transport(text) }
}

/// Reads a body up to `limit` bytes; a longer body is an error, never a silent cut.
pub async fn read_limited(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        if body.len() + chunk.len() > limit {
            return Err(FallError::Decode(format!("the answer is larger than {limit} bytes.")));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Escapes one query value: unreserved bytes stay, a space becomes `+`, the rest is `%XX`.
pub(crate) fn query_escape(text: &str) -> String {
    // `%` itself is escaped to `%25`, so a `%20` in the output can only come from a space.
    utf8_percent_encode(text, QUERY_ESCAPE).to_string().replace("%20", "+")
}

/// The first `max` characters of a body, for an error text.
pub(crate) fn excerpt(body: &[u8], max: usize) -> String {
    String::from_utf8_lossy(body).chars().take(max).collect()
}
