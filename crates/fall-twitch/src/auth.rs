//! Sign-in URL, token extraction, validation and revocation.

use fall_model::{AccessToken, FallError, Identity, Result};
use reqwest::StatusCode;
use serde_json::Value;

use crate::consts::{
    CLIENT_ID, FIRST_PARTY_CLIENT_IDS, LOGIN_PAGE_URL, REVOKE_CLIENT_ORDER, REVOKE_URL, SIGN_IN_REDIRECT_URI,
    TOKEN_LENGTH, VALIDATE_BODY_LIMIT, VALIDATE_URL,
};
use crate::http::{CommonHeaders, oauth_header, query_escape, read_limited, transport_error};

/// The only scheme, host and port the sign-in redirect lands on.
const REDIRECT_SCHEME: &str = "https";
const REDIRECT_HOST: &str = "www.twitch.tv";
const REDIRECT_PORT: u16 = 443;
/// The fragment key that carries the token.
const TOKEN_KEY: &str = "access_token=";

/// The Twitch login page that redirects to `https://www.twitch.tv/#access_token=...`:
///
/// `https://www.twitch.tv/login?client_id=<CLIENT_ID>&redirect_params=<query_escape(
/// "client_id=<CLIENT_ID>&redirect_uri=" + query_escape("https://www.twitch.tv/") +
/// "&response_type=token")>`
///
/// The redirect address is escaped twice: once as a value and once with the whole query.
pub fn login_url() -> String {
    let redirect = query_escape(&format!(
        "client_id={CLIENT_ID}&redirect_uri={}&response_type=token",
        query_escape(SIGN_IN_REDIRECT_URI)
    ));
    format!("{LOGIN_PAGE_URL}?client_id={CLIENT_ID}&redirect_params={redirect}")
}

/// True when `url` is the sign-in redirect that carries a token: scheme `https`, host exactly
/// `www.twitch.tv`, no user info, port empty or 443, and a fragment with `access_token=`.
/// The query is never read: Twitch puts the token only in the fragment, and a page could
/// craft a query that looks like one. The login window uses this to stop the navigation.
pub fn is_token_redirect(url: &url::Url) -> bool {
    url.scheme() == REDIRECT_SCHEME
        && url.host_str() == Some(REDIRECT_HOST)
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(REDIRECT_PORT)
        && url.fragment().is_some_and(|fragment| fragment.split('&').any(|part| part.starts_with(TOKEN_KEY)))
}

/// Extracts the token from an address with a fragment, or accepts a bare token.
/// The first `access_token=` part whose value is a bare token wins.
/// Anything else is `FallError::NoToken`, which carries no part of the input, because the
/// shell logs the error text. Never log the input.
pub fn parse_token(text: &str) -> Result<AccessToken> {
    let trimmed = text.trim();
    if let Some(token) = token_from_address(trimmed) {
        return Ok(AccessToken::new(token));
    }
    if is_bare_token(trimmed) {
        return Ok(AccessToken::new(trimmed));
    }
    Err(FallError::NoToken)
}

fn token_from_address(text: &str) -> Option<&str> {
    let (_, fragment) = text.split_once('#')?;
    fragment.split('&').filter_map(|part| part.strip_prefix(TOKEN_KEY)).find(|token| is_bare_token(token))
}

/// Exactly 30 ASCII letters and digits.
pub fn is_bare_token(text: &str) -> bool {
    text.len() == TOKEN_LENGTH && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// `GET /oauth2/validate` with only `Authorization: OAuth <token>`. 401 and a client ID
/// outside `FIRST_PARTY_CLIENT_IDS` are `FallError::InvalidToken`; another status is
/// `FallError::HttpStatus`. Not rate limited.
pub async fn validate(http: &reqwest::Client, token: &AccessToken) -> Result<Identity> {
    validate_at(VALIDATE_URL, http, token).await
}

/// [`validate`] against `url`.
pub(crate) async fn validate_at(url: &str, http: &reqwest::Client, token: &AccessToken) -> Result<Identity> {
    // Validate carries no client headers, so `CommonHeaders` is not applied.
    let response = http
        .get(url)
        .header(reqwest::header::AUTHORIZATION, oauth_header(token)?)
        .send()
        .await
        .map_err(transport_error)?;
    let status = response.status();
    let body = read_limited(response, VALIDATE_BODY_LIMIT).await?;
    if status == StatusCode::UNAUTHORIZED {
        return Err(FallError::InvalidToken("Twitch answered HTTP 401".into()));
    }
    if status != StatusCode::OK {
        return Err(FallError::HttpStatus { status: status.as_u16(), body: String::new() });
    }
    let value: Value = serde_json::from_slice(&body)
        .map_err(|error| FallError::Decode(format!("the token check answer is not JSON: {error}")))?;
    let answer = fall_parse::validate::parse_validate(&value)?;
    // Twitch mints a token for whichever first-party client a person signed in with, and
    // GraphQL is asked as the Android app, so any of the three is accepted.
    if !FIRST_PARTY_CLIENT_IDS.contains(&answer.client_id.as_str()) {
        return Err(FallError::InvalidToken(format!("client \"{}\" is not a Twitch client", answer.client_id)));
    }
    Ok(Identity { user_id: answer.user_id, login: answer.login })
}

/// POSTs `client_id=<id>&token=<token>` for each ID in `REVOKE_CLIENT_ORDER`; the first 200
/// wins, after three failures the last error is returned. Not rate limited.
pub async fn revoke(http: &reqwest::Client, headers: &CommonHeaders, token: &AccessToken) -> Result<()> {
    revoke_at(REVOKE_URL, http, headers, token).await
}

/// [`revoke`] against `url`.
pub(crate) async fn revoke_at(
    url: &str,
    http: &reqwest::Client,
    headers: &CommonHeaders,
    token: &AccessToken,
) -> Result<()> {
    // Twitch matches a token to the client that minted it, and the stored token may come
    // from any first-party client, so each is tried until one is accepted.
    let mut last_error = None;
    for client_id in REVOKE_CLIENT_ORDER {
        match revoke_once(url, http, headers, token, client_id).await {
            Ok(()) => return Ok(()),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| FallError::Transport("no client ID was left to revoke with".into())))
}

async fn revoke_once(
    url: &str,
    http: &reqwest::Client,
    headers: &CommonHeaders,
    token: &AccessToken,
    client_id: &str,
) -> Result<()> {
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", client_id)
        .append_pair("token", token.expose())
        .finish();
    let response = headers
        .apply(http.post(url))
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .map_err(transport_error)?;
    // The body is not read: only the status decides.
    let status = response.status();
    if status == StatusCode::OK {
        Ok(())
    } else {
        Err(FallError::HttpStatus { status: status.as_u16(), body: String::new() })
    }
}
