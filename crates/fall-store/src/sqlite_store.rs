//! [`SqliteStore`]: `fall_model::Store` over [`crate::db::Db`]. Each method is one
//! `Db::call` into the module that owns the table. Arguments are cloned into the call because
//! the work runs on the blocking pool, which needs owned data. What nobody could restore after a
//! power cut goes through `Db::call_durable`: the sign-in and its removal, the settings, a claimed
//! drop, the result of a bet, and the bet itself, which must be known before it is sent. The rest is
//! bookkeeping.

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use fall_model::points::{BalancePoint, BalanceRecord, BetResult, PayoutSource, PointsEventRecord, PredictionRecord};
use fall_model::store::{ClaimCounts, ClaimRecord, StoredToken, WatchTime};
use fall_model::{AccessToken, PointsSettings, Result, Settings, Store};

use crate::db::Db;
use crate::paths::DataPaths;
use crate::{balances, claims, predictions, settings, token, watch_time};

/// The production store.
#[derive(Debug, Clone)]
pub struct SqliteStore {
    db: Db,
}

impl SqliteStore {
    /// Opens `fall.sqlite` under `paths`, creating the folder, the file and the schema.
    pub fn open(paths: &DataPaths) -> Result<Self> {
        paths.create()?;
        Ok(Self { db: Db::open(&paths.database())? })
    }
}

#[async_trait]
impl Store for SqliteStore {
    async fn load_settings(&self) -> Result<Settings> {
        self.db.call(|connection| settings::load(connection)).await
    }

    async fn save_settings(&self, settings: &Settings) -> Result<()> {
        let record = settings.clone();
        self.db.call_durable(move |connection| settings::save(connection, &record)).await
    }

    async fn load_points_settings(&self) -> Result<PointsSettings> {
        self.db.call(|connection| settings::load_points(connection)).await
    }

    async fn save_points_settings(&self, settings: &PointsSettings) -> Result<()> {
        let record = settings.clone();
        self.db.call_durable(move |connection| settings::save_points(connection, &record)).await
    }

    async fn load_token(&self) -> Result<Option<StoredToken>> {
        self.db.call(|connection| token::load(connection)).await
    }

    async fn save_token(&self, token: &AccessToken, at: DateTime<Utc>) -> Result<()> {
        let secret = token.clone();
        self.db.call_durable(move |connection| token::save(connection, &secret, at)).await
    }

    async fn delete_token(&self) -> Result<()> {
        self.db.call_durable(token::delete).await
    }

    async fn device_id(&self) -> Result<String> {
        self.db.call_durable(settings::device_id).await
    }

    async fn insert_claim(&self, claim: &ClaimRecord) -> Result<bool> {
        let claim = claim.clone();
        self.db.call_durable(move |connection| claims::insert(connection, &claim)).await
    }

    async fn recent_claims(&self, limit: u32) -> Result<Vec<ClaimRecord>> {
        self.db.call(move |connection| claims::recent(connection, limit)).await
    }

    async fn claim_counts(&self, today_from: DateTime<Utc>, today_to: DateTime<Utc>) -> Result<ClaimCounts> {
        self.db.call(move |connection| claims::counts(connection, today_from, today_to)).await
    }

    async fn claims_since(&self, from: DateTime<Utc>) -> Result<Vec<ClaimRecord>> {
        self.db.call(move |connection| claims::since(connection, from)).await
    }

    async fn add_watch_time(&self, day: NaiveDate, game: &str, seconds: i64) -> Result<()> {
        let row = WatchTime { day, game: game.to_owned(), seconds };
        self.db.call(move |connection| watch_time::add(connection, &row)).await
    }

    async fn watch_time_since(&self, from: NaiveDate) -> Result<Vec<WatchTime>> {
        self.db.call(move |connection| watch_time::since(connection, from)).await
    }

    async fn first_watch_day(&self) -> Result<Option<NaiveDate>> {
        self.db.call(|connection| watch_time::first_day(connection)).await
    }

    async fn insert_prediction(&self, record: &PredictionRecord) -> Result<()> {
        let record = record.clone();
        self.db.call_durable(move |connection| predictions::insert(connection, &record)).await
    }

    async fn delete_prediction(&self, event_id: &str) -> Result<bool> {
        let event_id = event_id.to_owned();
        self.db.call(move |connection| predictions::delete_pending(connection, &event_id)).await
    }

    async fn settle_prediction(
        &self,
        event_id: &str,
        result: BetResult,
        points_won: i64,
        at: DateTime<Utc>,
        source: PayoutSource,
    ) -> Result<bool> {
        let event_id = event_id.to_owned();
        self.db
            .call_durable(move |connection| predictions::settle(connection, &event_id, result, points_won, at, source))
            .await
    }

    async fn expire_predictions(&self, placed_before: DateTime<Utc>) -> Result<u64> {
        self.db.call(move |connection| predictions::expire(connection, placed_before)).await
    }

    async fn predictions(&self, limit: u32) -> Result<Vec<PredictionRecord>> {
        self.db.call(move |connection| predictions::recent(connection, limit)).await
    }

    async fn record_balance(&self, balance: &BalanceRecord) -> Result<()> {
        let balance = balance.clone();
        self.db.call(move |connection| balances::record(connection, &balance)).await
    }

    async fn balances(&self) -> Result<Vec<BalanceRecord>> {
        self.db.call(|connection| balances::all(connection)).await
    }

    async fn balance_history(&self, channel_id: &str, since: DateTime<Utc>) -> Result<Vec<BalancePoint>> {
        let channel_id = channel_id.to_owned();
        self.db.call(move |connection| balances::history(connection, &channel_id, since)).await
    }

    async fn record_points_event(&self, event: &PointsEventRecord) -> Result<()> {
        let event = event.clone();
        self.db.call(move |connection| balances::record_event(connection, &event)).await
    }

    async fn points_events(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<PointsEventRecord>> {
        self.db.call(move |connection| balances::events(connection, from, to)).await
    }
}
