//! PubSub topics, the topic budget, the typed event stream and the PubSub traits.
//!
//! Fall uses one websocket, and Twitch allows 50 topics on it. The budget below is the only
//! place the tracked-channel cap is derived.

use std::collections::BTreeSet;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;

use crate::auth::AccessToken;
use crate::error::Result;
use crate::points::{PointsEarned, PredictionEvent, PredictionResult, PredictionUpdateKind};

/// Twitch's topic limit for one PubSub connection.
pub const TOPICS_PER_CONNECTION: usize = 50;
/// Account topics: drop events, onsite notifications, community points, predictions.
pub const USER_TOPIC_COUNT: usize = 4;
/// Topics only the watched channel adds: predictions.
pub const WATCHED_CHANNEL_EXTRA_TOPICS: usize = 1;
/// Topics every tracked channel adds: stream state and broadcast settings.
pub const TOPICS_PER_TRACKED_CHANNEL: usize = 2;
/// Channels tracked for stream events, the watched channel included:
/// `(50 - 4 - 1) / 2 = 22`, so 21 standby channels plus the watched one. One topic is left
/// over, half of what another channel needs.
pub const MAX_TRACKED_CHANNELS: usize =
    (TOPICS_PER_CONNECTION - USER_TOPIC_COUNT - WATCHED_CHANNEL_EXTRA_TOPICS) / TOPICS_PER_TRACKED_CHANNEL;

const _: () = assert!(
    USER_TOPIC_COUNT + WATCHED_CHANNEL_EXTRA_TOPICS + MAX_TRACKED_CHANNELS * TOPICS_PER_TRACKED_CHANNEL
        <= TOPICS_PER_CONNECTION
);

/// One PubSub topic. The wire form is `<prefix>.<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Topic {
    /// `user-drop-events.<user_id>`: drop progress and claims.
    UserDropEvents(String),
    /// `onsite-notifications.<user_id>`: reward notifications.
    OnsiteNotifications(String),
    /// `community-points-user-v1.<user_id>`: chests and points earned.
    CommunityPointsUser(String),
    /// `predictions-user-v1.<user_id>`: results of the account's bets.
    PredictionsUser(String),
    /// `video-playback-by-id.<channel_id>`: stream up, down, viewer count.
    VideoPlayback(String),
    /// `broadcast-settings-update.<channel_id>`: game changes.
    BroadcastSettings(String),
    /// `predictions-channel-v1.<channel_id>`: prediction events of the watched channel.
    PredictionsChannel(String),
}

impl Topic {
    /// The topic name before the dot.
    pub fn prefix(&self) -> &'static str {
        match self {
            Self::UserDropEvents(_) => "user-drop-events",
            Self::OnsiteNotifications(_) => "onsite-notifications",
            Self::CommunityPointsUser(_) => "community-points-user-v1",
            Self::PredictionsUser(_) => "predictions-user-v1",
            Self::VideoPlayback(_) => "video-playback-by-id",
            Self::BroadcastSettings(_) => "broadcast-settings-update",
            Self::PredictionsChannel(_) => "predictions-channel-v1",
        }
    }

    /// The user or channel ID after the dot.
    pub fn id(&self) -> &str {
        match self {
            Self::UserDropEvents(id)
            | Self::OnsiteNotifications(id)
            | Self::CommunityPointsUser(id)
            | Self::PredictionsUser(id)
            | Self::VideoPlayback(id)
            | Self::BroadcastSettings(id)
            | Self::PredictionsChannel(id) => id,
        }
    }

    /// The text sent in LISTEN and UNLISTEN frames.
    pub fn wire(&self) -> String {
        format!("{}.{}", self.prefix(), self.id())
    }

    /// What the log may call the topic. The ID of an account topic names the person who is signed
    /// in, so it stays out.
    pub fn loggable(&self) -> String {
        match self {
            Self::UserDropEvents(_)
            | Self::OnsiteNotifications(_)
            | Self::CommunityPointsUser(_)
            | Self::PredictionsUser(_) => self.prefix().to_owned(),
            Self::VideoPlayback(_) | Self::BroadcastSettings(_) | Self::PredictionsChannel(_) => self.wire(),
        }
    }

    /// Reads a wire topic back; the ID is everything after the last dot.
    pub fn parse(wire: &str) -> Option<Self> {
        let (prefix, id) = wire.rsplit_once('.')?;
        if id.is_empty() {
            return None;
        }
        let id = id.to_owned();
        let topic = match prefix {
            "user-drop-events" => Self::UserDropEvents(id),
            "onsite-notifications" => Self::OnsiteNotifications(id),
            "community-points-user-v1" => Self::CommunityPointsUser(id),
            "predictions-user-v1" => Self::PredictionsUser(id),
            "video-playback-by-id" => Self::VideoPlayback(id),
            "broadcast-settings-update" => Self::BroadcastSettings(id),
            "predictions-channel-v1" => Self::PredictionsChannel(id),
            _ => return None,
        };
        Some(topic)
    }

    /// The four account topics, always subscribed while signed in.
    pub fn user_topics(user_id: &str) -> [Self; USER_TOPIC_COUNT] {
        [
            Self::UserDropEvents(user_id.to_owned()),
            Self::OnsiteNotifications(user_id.to_owned()),
            Self::CommunityPointsUser(user_id.to_owned()),
            Self::PredictionsUser(user_id.to_owned()),
        ]
    }

    /// The two topics of every tracked channel.
    pub fn tracked_channel_topics(channel_id: &str) -> [Self; TOPICS_PER_TRACKED_CHANNEL] {
        [Self::VideoPlayback(channel_id.to_owned()), Self::BroadcastSettings(channel_id.to_owned())]
    }

    /// The extra topic of the watched channel.
    pub fn watched_channel_topics(channel_id: &str) -> [Self; WATCHED_CHANNEL_EXTRA_TOPICS] {
        [Self::PredictionsChannel(channel_id.to_owned())]
    }
}

/// Connection changes, reported so the engine can log them and resubscribe nothing itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Connected,
    Disconnected { reason: String, retry_in: Duration },
}

/// Every PubSub message Fall acts on, already decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PubSubEvent {
    /// `user-drop-events` `drop-progress`.
    DropProgress { drop_id: String, current_minutes: i64, required_minutes: i64 },
    /// `user-drop-events` `drop-claim`.
    DropClaim { drop_id: String, drop_instance_id: String },
    /// `onsite-notifications` `create-notification`.
    Notification { id: String, kind: String },
    /// `video-playback-by-id` `stream-up`.
    StreamUp { channel_id: String },
    /// `video-playback-by-id` `stream-down`.
    StreamDown { channel_id: String },
    /// `video-playback-by-id` `viewcount`.
    ViewCount { channel_id: String, viewers: i64 },
    /// `broadcast-settings-update`; the channel now streams this game.
    GameChanged { channel_id: String, game_id: String, game_name: String },
    /// `community-points-user-v1` `claim-available`: a chest on `channel_id`.
    ClaimAvailable { channel_id: String, claim_id: String },
    /// `community-points-user-v1` `points-earned`.
    PointsEarned(PointsEarned),
    /// `community-points-user-v1` `points-spent`, when it carries a balance.
    PointsSpent { channel_id: String, balance: i64 },
    /// `predictions-channel-v1` messages.
    Prediction { kind: PredictionUpdateKind, event: PredictionEvent },
    /// `predictions-user-v1` `prediction-result`.
    PredictionResult(PredictionResult),
    /// The websocket connected or dropped.
    Connection(ConnectionState),
}

/// What a PubSub connection needs to authenticate. [`AccessToken`]'s Debug hides the token.
#[derive(Debug, Clone)]
pub struct PubSubAuth {
    pub token: AccessToken,
}

/// One live PubSub connection. Dropping it without [`PubSub::close`] also stops it.
#[async_trait]
pub trait PubSub: Send + Sync {
    /// Replaces the topic set. LISTEN and UNLISTEN go out for the difference only.
    /// Returns `FallError::PubSub` when the set exceeds [`TOPICS_PER_CONNECTION`].
    fn set_topics(&self, topics: BTreeSet<Topic>) -> Result<()>;

    /// Closes the socket and ends the connection task.
    async fn close(&self);
}

/// Opens PubSub connections. The engine opens one per sign-in and closes it on sign-out.
pub trait PubSubFactory: Send + Sync {
    /// Starts the connection task (call it inside a tokio runtime). Decoded events arrive on
    /// `events` until it is closed. The engine passes a fresh channel per connection, so
    /// events of an old connection can never reach a new session.
    fn open(&self, auth: PubSubAuth, events: mpsc::Sender<PubSubEvent>) -> Box<dyn PubSub>;
}
