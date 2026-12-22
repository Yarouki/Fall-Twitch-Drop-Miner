//! Persistence the engine depends on. `fall-store` implements it over SQLite.

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::AccessToken;
use crate::error::Result;
use crate::points::{BalancePoint, BalanceRecord, BetResult, PayoutSource, PointsEventRecord, PredictionRecord};
use crate::settings::{PointsSettings, Settings};

/// One claimed drop. `drop_id` is unique: a second insert of the same drop is skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRecord {
    pub drop_id: String,
    pub drop_name: String,
    pub campaign_id: String,
    pub game: String,
    /// Benefit names joined with `", "`.
    pub rewards: String,
    pub claimed_at: DateTime<Utc>,
    /// Picture of the first reward that has one, kept because the campaign leaves the inventory
    /// soon after. Empty when none was known, and in rows older than this field.
    pub image_url: String,
}

/// How long one game was watched on one local day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchTime {
    pub day: NaiveDate,
    /// Game display name; empty when the channel named no game.
    pub game: String,
    pub seconds: i64,
}

/// Claim row counts for the status line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClaimCounts {
    pub total: i64,
    pub today: i64,
}

/// The decrypted token and when it was stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredToken {
    pub token: AccessToken,
    pub updated_at: DateTime<Utc>,
}

/// Everything Fall keeps on disk.
///
/// Times are UTC. "Today" is passed in as a half-open UTC range `[from, to)` and a local day as
/// its date, both computed by a [`crate::Clock`], so the store never reads the system clock or
/// time zone itself.
#[async_trait]
pub trait Store: Send + Sync {
    /// Mining settings; a missing or unreadable key keeps its default.
    async fn load_settings(&self) -> Result<Settings>;
    /// Writes every mining setting in one transaction.
    async fn save_settings(&self, settings: &Settings) -> Result<()>;
    /// Points settings; a missing or unreadable key keeps its default.
    async fn load_points_settings(&self) -> Result<PointsSettings>;
    /// Writes every points setting in one transaction.
    async fn save_points_settings(&self, settings: &PointsSettings) -> Result<()>;

    /// The stored token, decrypted, or `None` when signed out.
    async fn load_token(&self) -> Result<Option<StoredToken>>;
    /// Encrypts and stores the token, replacing any previous one.
    async fn save_token(&self, token: &AccessToken, at: DateTime<Utc>) -> Result<()>;
    /// Deletes the stored token.
    async fn delete_token(&self) -> Result<()>;
    /// The device ID, minted (UUID v4) and stored on first use.
    async fn device_id(&self) -> Result<String>;

    /// Inserts a claim. `Ok(false)` when the drop was already recorded.
    async fn insert_claim(&self, claim: &ClaimRecord) -> Result<bool>;
    /// Newest claims first, at most `limit`.
    async fn recent_claims(&self, limit: u32) -> Result<Vec<ClaimRecord>>;
    /// Total claims and claims with `claimed_at` in `[today_from, today_to)`.
    async fn claim_counts(&self, today_from: DateTime<Utc>, today_to: DateTime<Utc>) -> Result<ClaimCounts>;
    /// Every claim with `claimed_at` at or after `from`, oldest first.
    async fn claims_since(&self, from: DateTime<Utc>) -> Result<Vec<ClaimRecord>>;

    /// Adds `seconds` to what `game` was watched on the local day `day`.
    async fn add_watch_time(&self, day: NaiveDate, game: &str, seconds: i64) -> Result<()>;
    /// Watch time of every local day from `from` on, oldest first, then by game.
    async fn watch_time_since(&self, from: NaiveDate) -> Result<Vec<WatchTime>>;
    /// The first local day with watch time, or `None` before the first one.
    async fn first_watch_day(&self) -> Result<Option<NaiveDate>>;

    /// Records a bet (result `Pending`) before MakePrediction is sent, so a restart never bets
    /// on the same event again. The event ID is unique.
    async fn insert_prediction(&self, record: &PredictionRecord) -> Result<()>;
    /// Removes the `Pending` bet of an event Twitch refused. `Ok(false)` when no such row.
    async fn delete_prediction(&self, event_id: &str) -> Result<bool>;
    /// Sets the result of a bet, if it is still `Pending` or `Unknown`. An `Exact` WIN may
    /// also replace `points_won` of a row already settled as WIN, because the channel topic
    /// stores an estimate first; the settle time stays. `Ok(false)` when nothing changed.
    async fn settle_prediction(
        &self,
        event_id: &str,
        result: BetResult,
        points_won: i64,
        at: DateTime<Utc>,
        source: PayoutSource,
    ) -> Result<bool>;
    /// Turns `Pending` bets placed before `placed_before` into `Unknown`. Returns how many.
    async fn expire_predictions(&self, placed_before: DateTime<Utc>) -> Result<u64>;
    /// Newest bets first, at most `limit`. Keeps at most 500 rows overall.
    async fn predictions(&self, limit: u32) -> Result<Vec<PredictionRecord>>;

    /// Stores the latest balance of a channel. Appends a history point only when the
    /// channel's last point is at least 5 minutes old, so 1,000 points per channel cover
    /// about three days of watching; older points are deleted past 1,000.
    async fn record_balance(&self, balance: &BalanceRecord) -> Result<()>;
    /// Latest balance of every channel seen, highest balance first.
    async fn balances(&self) -> Result<Vec<BalanceRecord>>;
    /// History points of one channel at or after `since`, oldest first.
    async fn balance_history(&self, channel_id: &str, since: DateTime<Utc>) -> Result<Vec<BalancePoint>>;

    /// Stores one `points-earned` event and deletes events older than 400 days.
    async fn record_points_event(&self, event: &PointsEventRecord) -> Result<()>;
    /// Points events with `at` in `[from, to)`, oldest first.
    async fn points_events(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<PointsEventRecord>>;
}
