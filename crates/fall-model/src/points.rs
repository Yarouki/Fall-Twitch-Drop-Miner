//! Channel points and prediction data.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::settings::BetStrategy;

/// `reason_code` Twitch sends for a watch-streak bonus.
pub const REASON_WATCH_STREAK: &str = "WATCH_STREAK";
/// `reason_code` Twitch sends for a bonus chest.
pub const REASON_CLAIM: &str = "CLAIM";

/// `ChannelPointsContext` answer for one channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPointsContext {
    pub channel_id: String,
    /// `None` when the channel has no channel points programme.
    pub balance: Option<i64>,
    /// `availableClaim.id`, a chest ready to claim.
    pub available_claim_id: Option<String>,
}

/// A `points-earned` message from `community-points-user-v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointsEarned {
    pub channel_id: String,
    /// `point_gain.total_points`.
    pub total_points: i64,
    /// Raw `point_gain.reason_code`; unknown codes are kept, never rejected.
    pub reason_code: String,
    /// `balance.balance`, when present.
    pub balance: Option<i64>,
    pub at: DateTime<Utc>,
}

/// Prediction event status. `Active` is the only status Fall bets in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PredictionStatus {
    Active,
    Locked,
    ResolvePending,
    Resolved,
    CancelPending,
    Canceled,
    /// Any value Fall does not know, kept for the log.
    #[serde(untagged)]
    Unknown(String),
}

impl PredictionStatus {
    /// Maps Twitch's status text.
    pub fn from_wire(text: &str) -> Self {
        match text {
            "ACTIVE" => Self::Active,
            "LOCKED" => Self::Locked,
            "RESOLVE_PENDING" => Self::ResolvePending,
            "RESOLVED" => Self::Resolved,
            "CANCEL_PENDING" => Self::CancelPending,
            "CANCELED" => Self::Canceled,
            other => Self::Unknown(other.to_owned()),
        }
    }

    /// True for statuses that end a prediction.
    pub fn is_final(&self) -> bool {
        matches!(self, Self::Resolved | Self::Canceled)
    }
}

/// The `type` of a `predictions-channel-v1` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PredictionUpdateKind {
    Created,
    Updated,
    Locked,
    Ended,
    Other(String),
}

/// One outcome of a prediction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredictionOutcome {
    pub id: String,
    pub title: String,
    pub total_points: i64,
    pub total_users: i64,
    /// `badge.version`; `"1"` marks the winner when `winning_outcome_id` is missing.
    pub badge_version: String,
}

/// A prediction event as the channel topic reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictionEvent {
    pub id: String,
    pub channel_id: String,
    pub title: String,
    pub status: PredictionStatus,
    /// Start of the betting window. Twitch may send nine fractional digits.
    pub created_at: Option<DateTime<Utc>>,
    pub window_seconds: Option<i64>,
    pub outcomes: Vec<PredictionOutcome>,
    pub winning_outcome_id: Option<String>,
}

/// `prediction-result` kinds from `predictions-user-v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PredictionResultKind {
    Win,
    Lose,
    Refund,
}

/// A `prediction-result` message from `predictions-user-v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictionResult {
    pub event_id: String,
    pub kind: PredictionResultKind,
    /// Gross payout Twitch reports, when present.
    pub points_won: Option<i64>,
}

/// The input of one `MakePrediction` call. `transaction_id` stays the same across retries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictionBet {
    pub event_id: String,
    pub outcome_id: String,
    pub points: i64,
    pub transaction_id: String,
}

/// Outcome of a placed bet in the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BetResult {
    Pending,
    Win,
    Lose,
    Refunded,
    /// No result arrived within 24 hours or the channel went offline unresolved.
    Unknown,
}

/// Where a bet's result came from. The user topic (`predictions-user-v1`) carries Twitch's
/// exact payout; the channel topic's payout is estimated from the outcome totals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayoutSource {
    Estimated,
    Exact,
}

/// Strategy numbers recorded with a bet. Fields a strategy does not produce stay `None`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BetDiagnostics {
    pub top_pct: Option<f64>,
    pub second_pct: Option<f64>,
    pub gap: Option<f64>,
    pub edge: Option<f64>,
    pub stake_fraction: Option<f64>,
}

/// One outcome's pool at bet time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketEntry {
    pub id: String,
    pub users: i64,
    pub points: i64,
}

/// One placed bet, as stored and as the UI reads it (`get_predictions`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PredictionRecord {
    pub event_id: String,
    pub channel_id: String,
    /// Lowercase login, never a display name.
    pub channel_login: String,
    pub title: String,
    pub strategy: BetStrategy,
    pub outcome_id: String,
    pub outcome_title: String,
    pub points_bet: i64,
    pub result: BetResult,
    /// Gross payout including the stake; 0 for a loss.
    pub points_won: i64,
    pub placed_at: DateTime<Utc>,
    pub settled_at: Option<DateTime<Utc>>,
    pub diagnostics: BetDiagnostics,
    pub market: Vec<MarketEntry>,
    /// Total pool divided by the chosen pool at bet time.
    pub payout: f64,
    pub voters: i64,
    pub transaction_id: String,
}

/// Latest known balance on one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceRecord {
    pub channel_id: String,
    pub login: String,
    pub display_name: String,
    pub balance: i64,
    pub updated_at: DateTime<Utc>,
}

/// One point of a channel's balance history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalancePoint {
    pub at: DateTime<Utc>,
    pub balance: i64,
}

/// One `points-earned` event as stored, for "earned today" and watch streaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointsEventRecord {
    pub channel_id: String,
    pub login: String,
    pub at: DateTime<Utc>,
    pub points: i64,
    pub reason_code: String,
}
