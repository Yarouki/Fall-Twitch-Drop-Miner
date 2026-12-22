//! Lookups the pages ask for that are not part of mining: the game search and the followed
//! channels. They run on the caller's task with the session's client, so a slow answer never
//! holds the actor.

use std::collections::HashMap;
use std::sync::Arc;

use fall_model::{FallError, FollowedChannel, Result};
use tokio::time::Instant;

use crate::consts::{FOLLOWED_CACHE_TTL, FOLLOWED_LIVE_TTL, GAME_SEARCH_MAX_CHARS};

/// The search text as Twitch is asked for it: trimmed, 1 to [`GAME_SEARCH_MAX_CHARS`]
/// characters.
pub fn game_query(text: &str) -> Result<String> {
    let query = text.trim();
    let length = query.chars().count();
    if length == 0 || length > GAME_SEARCH_MAX_CHARS {
        return Err(FallError::InvalidSetting(format!("A game search needs 1 to {GAME_SEARCH_MAX_CHARS} characters.")));
    }
    Ok(query.to_owned())
}

/// The last read of the followed channels, whose they were, and when Twitch last said which
/// of them are live.
#[derive(Debug, Clone)]
pub struct FollowedCache {
    user_id: String,
    read_at: Instant,
    /// `None` until the first live read after the list was read.
    live_at: Option<Instant>,
    channels: Arc<Vec<FollowedChannel>>,
}

impl FollowedCache {
    pub fn new(user_id: String, read_at: Instant, channels: Vec<FollowedChannel>) -> Self {
        Self { user_id, read_at, live_at: None, channels: Arc::new(channels) }
    }

    /// The list as read, with the latest live flags.
    pub fn channels(&self) -> Arc<Vec<FollowedChannel>> {
        self.channels.clone()
    }

    /// The cached list belongs to `user_id` and is younger than [`FOLLOWED_CACHE_TTL`].
    /// Another account after a new sign-in never sees it.
    pub fn is_fresh(&self, user_id: &str, now: Instant) -> bool {
        now.saturating_duration_since(self.read_at) < FOLLOWED_CACHE_TTL && self.user_id == user_id
    }

    /// The live flags were set less than [`FOLLOWED_LIVE_TTL`] ago.
    pub fn live_is_fresh(&self, now: Instant) -> bool {
        self.live_at.is_some_and(|at| now.saturating_duration_since(at) < FOLLOWED_LIVE_TTL)
    }

    /// The logins to ask about.
    pub fn logins(&self) -> Vec<String> {
        self.channels.iter().map(|channel| channel.login.clone()).collect()
    }

    /// Marks each channel live with its viewers when its login is in `live`, in any case, and
    /// every other one offline. A failed read passes an empty map, so an unknown state shows as
    /// offline.
    pub fn set_live(&mut self, live: &HashMap<String, i64>, now: Instant) {
        for channel in Arc::make_mut(&mut self.channels) {
            let viewers = live.get(&channel.login.to_lowercase());
            channel.live = viewers.is_some();
            channel.viewers = viewers.copied().unwrap_or(0);
        }
        self.live_at = Some(now);
    }
}
