//! `PlaybackAccessToken`: the signed token for a channel's playlist.

use fall_model::{FallError, Result};
use serde_json::Value;

use crate::value::{object_at, text};

/// The signed playback token for one channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackToken {
    pub value: String,
    pub signature: String,
}

/// Reads `streamPlaybackAccessToken.value` and `.signature`. A missing object is
/// `FallError::Playlist("no playback token for <login>")`.
pub fn parse_playback_token(data: &Value, login: &str) -> Result<PlaybackToken> {
    let token = object_at(data, &["streamPlaybackAccessToken"])
        .ok_or_else(|| FallError::Playlist(format!("no playback token for {login}")))?;
    Ok(PlaybackToken { value: text(token, "value"), signature: text(token, "signature") })
}
