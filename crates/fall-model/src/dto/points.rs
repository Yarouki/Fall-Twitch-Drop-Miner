//! DTOs of the channel points commands.

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::channel::FollowedChannel;
use crate::dto::miner::WatchMode;
use crate::points::{BalancePoint, PredictionRecord, PredictionStatus};

/// The watched channel's points state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PointsChannelView {
    pub channel_id: String,
    pub login: String,
    pub display_name: String,
    /// `None` when the channel has no channel points programme, or before the first poll.
    pub balance: Option<i64>,
    /// False when Twitch reported no points programme for this channel.
    pub points_enabled: bool,
    /// A `WATCH_STREAK` bonus arrived for this channel today.
    pub streak_today: bool,
}

/// The last bonus chest Fall claimed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChestView {
    pub channel_login: String,
    /// Exact points from `points-earned` with reason `CLAIM`; `None` until it arrives.
    pub points: Option<i64>,
    pub at: DateTime<Utc>,
}

/// A prediction on the watched channel that Fall saw open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpenPredictionView {
    pub event_id: String,
    pub channel_login: String,
    pub title: String,
    pub status: PredictionStatus,
    /// When the scheduled bet fires; `None` when no bet is planned.
    pub bet_at: Option<DateTime<Utc>>,
    /// Why no bet is planned (betting off, a strategy skip, balance below the minimum).
    pub skip_reason: String,
}

/// One channel of the idle list with what Fall last saw of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IdleChannelView {
    pub login: String,
    /// `None` until Fall checked the channel.
    pub online: Option<bool>,
    pub watching: bool,
}

/// `get_points_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PointsStatus {
    pub mode: WatchMode,
    pub watching: Option<PointsChannelView>,
    /// Sum of `points-earned` today (local day).
    pub earned_today: i64,
    /// Net of bets settled today: payouts minus stakes.
    pub prediction_net_today: i64,
    pub last_chest: Option<ChestView>,
    pub open_predictions: Vec<OpenPredictionView>,
    pub idle_channels: Vec<IdleChannelView>,
}

/// One channel balance for the balances list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelBalanceView {
    pub channel_id: String,
    pub login: String,
    pub display_name: String,
    pub balance: i64,
    /// Points gained on this channel since Fall started.
    pub session_gain: i64,
    pub updated_at: DateTime<Utc>,
    pub streak_today: bool,
}

/// `get_channel_balances`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelBalancesResponse {
    pub channels: Vec<ChannelBalanceView>,
}

/// `get_balance_history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BalanceHistoryResponse {
    pub channel_id: String,
    pub points: Vec<BalancePoint>,
}

/// `get_predictions`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PredictionsResponse {
    pub predictions: Vec<PredictionRecord>,
}

/// `get_followed_channels`: the channels the idle list can pick from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FollowedChannelsResponse {
    pub channels: Vec<FollowedChannel>,
}
