//! Asks GitHub which version of Fall is the newest. Nothing is downloaded: the interface shows a
//! line with a link, and the person decides.

use std::time::Duration;

use fall_model::{FallError, Result};
use fall_twitch::http::{read_limited, transport_error};
use reqwest::StatusCode;
use reqwest::header::ACCEPT;
use serde_json::Value;

/// The newest release of the public repository.
const LATEST: &str = "https://api.github.com/repos/Yarouki/Fall-Twitch-Drop-Miner/releases/latest";
/// Longest wait for the answer.
const TIMEOUT: Duration = Duration::from_secs(10);
/// Largest answer read. It holds the release notes, which are a few kilobytes.
const LARGEST: usize = 1024 * 1024;

/// The newest version, such as `1.2.0`, or `None` when nothing is released.
pub async fn latest() -> Result<Option<String>> {
    let client = reqwest::Client::builder()
        // GitHub refuses a request without a name.
        .user_agent(concat!("Fall/", env!("CARGO_PKG_VERSION")))
        .timeout(TIMEOUT)
        .https_only(true)
        .build()
        .map_err(transport_error)?;
    let answer =
        client.get(LATEST).header(ACCEPT, "application/vnd.github+json").send().await.map_err(transport_error)?;
    let status = answer.status();
    version_in(status, &read_limited(answer, LARGEST).await?)
}

/// What GitHub's answer says about the newest version. Without a release it answers 404.
fn version_in(status: StatusCode, body: &[u8]) -> Result<Option<String>> {
    if status == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(FallError::Transport(format!("GitHub answered with status {}", status.as_u16())));
    }
    let release: Value =
        serde_json::from_slice(body).map_err(|error| FallError::Decode(format!("GitHub's answer: {error}")))?;
    Ok(release["tag_name"].as_str().and_then(version_of))
}

/// `v1.2.0` or `1.2.0` as `1.2.0`. Anything else is no version, so a tag never puts words into
/// the interface.
fn version_of(tag: &str) -> Option<String> {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let parts: Vec<&str> = version.split('.').collect();
    let number = |part: &&str| (1..=5).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit());
    (parts.len() == 3 && parts.iter().all(number)).then(|| version.to_owned())
}
