//! The Twitch API surface the engine and the points logic depend on.
//!
//! `fall-twitch` implements both traits. Every method returns domain types
//! from this crate, never raw JSON.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;

use crate::auth::{AccessToken, ClientConfig, Identity, Profile};
use crate::campaign::{CurrentDrop, Game, Inventory};
use crate::channel::{Channel, ChannelFace, FollowedChannel};
use crate::error::Result;
use crate::points::{ChannelPointsContext, PredictionBet};

/// The IDs and the logins one [`TwitchApi::channel_faces`] call may name, each on its own. It is
/// also the most Twitch answers at once.
pub const FACES_PER_REQUEST: usize = 100;

/// The channel a watch beat is for, as the engine knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchTarget {
    pub channel_id: String,
    pub login: String,
    /// Empty when the engine has not seen the broadcast.
    pub broadcast_id: String,
    pub game_id: String,
    pub game_name: String,
}

impl WatchTarget {
    pub fn of(channel: &Channel) -> Self {
        Self {
            channel_id: channel.id.clone(),
            login: channel.login.clone(),
            broadcast_id: channel.broadcast_id.clone(),
            game_id: channel.game.id.clone(),
            game_name: channel.game.name.clone(),
        }
    }
}

/// What one successful watch beat did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchBeat {
    /// Segments asked for with HEAD in this beat; segments of earlier beats are not counted.
    pub new_segments: usize,
    /// Present when a `minute-watched` event was due in this beat.
    pub minute_watched: Option<MinuteWatched>,
}

/// The outcome of one `minute-watched` event. It never fails the beat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MinuteWatched {
    /// The beacon answered; Twitch takes the event with 204.
    Sent { host: String, status: u16 },
    /// The event could not be sent. The text names no address.
    Failed(String),
}

/// One signed-in Twitch client: a validated token, its limiters and its HTTP client.
#[async_trait]
pub trait TwitchApi: Send + Sync {
    /// The identity the token validated as.
    fn identity(&self) -> &Identity;

    /// Inventory, dashboard and campaign details merged.
    async fn fetch_inventory(&self) -> Result<Inventory>;

    /// Live channels of a game with drops enabled, at most `limit`.
    /// Every channel has `online = true`.
    async fn game_directory(&self, slug: &str, limit: u32) -> Result<Vec<Channel>>;

    /// One channel's stream state. `FallError::ChannelUnknown` when the login does not exist.
    async fn stream(&self, login: &str) -> Result<Channel>;

    /// Stream state of many logins, 20 per request, keyed by lowercase login.
    /// Logins Twitch does not know are left out.
    async fn streams(&self, logins: &[String]) -> Result<HashMap<String, Channel>>;

    /// The drop Twitch counts on a channel now; `None` when nothing is in progress.
    async fn current_drop(&self, channel_id: &str) -> Result<Option<CurrentDrop>>;

    /// Claims a drop by its `dropInstanceID`. `Ok(false)` means "not claimed", no error.
    async fn claim_drop(&self, claim_id: &str) -> Result<bool>;

    /// Deletes an onsite notification. An empty ID sends nothing.
    async fn delete_notification(&self, notification_id: &str) -> Result<()>;

    /// One watch beat on `target`: poll the lowest variant playlist, HEAD the segments not
    /// asked for yet, and send a `minute-watched` event when one is due.
    async fn send_watch(&self, target: &WatchTarget) -> Result<WatchBeat>;

    /// Segment hosts the watch beat reached for the first time in this session, each named
    /// once, so the engine can log where watch traffic goes.
    fn new_segment_hosts(&self) -> Vec<String> {
        Vec::new()
    }

    /// Revokes the token at Twitch, trying the three first-party client IDs in order.
    async fn revoke(&self) -> Result<()>;

    /// Balance and pending chest on a channel.
    async fn channel_points_context(&self, login: &str) -> Result<ChannelPointsContext>;

    /// Claims a bonus chest.
    async fn claim_community_points(&self, channel_id: &str, claim_id: &str) -> Result<()>;

    /// Places a bet. A mutation-level error is `FallError::PredictionRejected`.
    async fn make_prediction(&self, bet: &PredictionBet) -> Result<()>;

    /// Twitch categories whose name matches `query`, in Twitch's order, at most 20. Covers
    /// every game on Twitch, not only those with a campaign. The caller has trimmed and
    /// checked the query.
    async fn search_games(&self, query: &str) -> Result<Vec<Game>>;

    /// Every channel the signed-in account follows, newest follow first, each once. `live` is
    /// false on every entry; [`Self::live_viewers`] says which stream now.
    async fn followed_channels(&self) -> Result<Vec<FollowedChannel>>;

    /// The viewer count of each of `logins` that streams now, keyed by lowercase login. A
    /// channel that is offline or unknown to Twitch is left out.
    async fn live_viewers(&self, logins: &[String]) -> Result<HashMap<String, i64>>;

    /// Name and picture of the channels with these IDs and logins, at most
    /// [`FACES_PER_REQUEST`] of each. A channel unknown to Twitch is left out.
    async fn channel_faces(&self, ids: &[String], logins: &[String]) -> Result<Vec<ChannelFace>>;

    /// The display name and picture of the signed-in account.
    async fn own_profile(&self) -> Result<Profile>;
}

/// Builds and validates clients. The engine calls it on sign-in, reload and start-up.
#[async_trait]
pub trait TwitchConnector: Send + Sync {
    /// Builds a client for `token` and validates it. Only a valid token yields a client.
    async fn connect(&self, token: AccessToken, config: ClientConfig) -> Result<Arc<dyn TwitchApi>>;

    /// Revokes a token without a validated client, for sign-out after a 401 or a failed
    /// start-up validation. Same client-ID order as [`TwitchApi::revoke`].
    async fn revoke(&self, token: AccessToken, config: ClientConfig) -> Result<()>;
}
