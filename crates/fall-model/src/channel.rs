//! A Twitch channel as the engine tracks it.

use serde::{Deserialize, Serialize};

use crate::campaign::Game;
use crate::settings::LOGIN_MAX_LEN;

/// A channel, live or not. `game` is what the channel streams (or the campaign game the
/// scan assigned to it).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub login: String,
    pub display_name: String,
    pub game: Game,
    pub viewers: i64,
    pub online: bool,
    /// True when a campaign's allow list names the channel.
    pub acl: bool,
    /// The live broadcast's ID, empty when unknown. Only the watch beat reads it, so the UI
    /// never sees it.
    #[serde(skip)]
    pub broadcast_id: String,
}

/// A channel the signed-in account follows, as the idle channel picker lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowedChannel {
    pub id: String,
    /// Lowercase, as the idle list stores it.
    pub login: String,
    pub display_name: String,
    /// Empty when Twitch named no picture.
    pub profile_image_url: String,
    /// The channel streams now. False when Twitch did not say.
    pub live: bool,
    /// How many people watch it now; 0 while it is offline.
    pub viewers: i64,
}

/// Name and picture of any channel, as every list of channels shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelFace {
    pub id: String,
    /// Lowercase.
    pub login: String,
    pub display_name: String,
    /// 70 pixels wide. Empty when Twitch named no picture.
    pub profile_image_url: String,
}

/// Whether `text` can be a Twitch channel ID: digits only.
pub fn is_channel_id(text: &str) -> bool {
    (1..=20).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// A Twitch login lowercased, `[a-z0-9_]{1,25}`, or `None`. Accepts a pasted channel URL
/// (`twitch.tv/<login>`) as a convenience.
pub fn normalize_login(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let lower = trimmed.to_lowercase();
    let after_host = lower.find("twitch.tv/").map_or(lower.as_str(), |at| &lower[at + "twitch.tv/".len()..]);
    let login = after_host.split(['/', '?', '#']).next().unwrap_or_default().trim_start_matches('@');
    let valid = !login.is_empty()
        && login.len() <= LOGIN_MAX_LEN
        && login.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    valid.then(|| login.to_owned())
}
