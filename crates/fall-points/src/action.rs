//! Work the engine actor carries out for the points logic.

use chrono::{DateTime, Utc};
use fall_model::LogLevel;
use fall_model::points::{BalanceRecord, BetResult, PayoutSource, PointsEventRecord, PredictionBet, PredictionRecord};

/// One instruction from a points decision. The actor turns network actions into jobs whose
/// results come back through the matching `PointsState` method.
#[derive(Debug, Clone, PartialEq)]
pub enum PointsAction {
    /// ClaimCommunityPoints; result to [`crate::PointsState::on_chest_claimed`].
    ClaimChest { channel_id: String, claim_id: String },
    /// ChannelPointsContext; result to [`crate::PointsState::on_context`].
    PollChannel { channel_id: String, login: String },
    /// Wake the actor at `at` and call [`crate::PointsState::on_bet_due`].
    ScheduleBet { event_id: String, at: DateTime<Utc> },
    /// Drop a scheduled wake-up.
    CancelBet { event_id: String },
    /// Read a fresh balance for a due bet; result to [`crate::PointsState::on_bet_balance`].
    FetchBetBalance { event_id: String, login: String },
    /// MakePrediction; result to [`crate::PointsState::on_bet_placed`].
    PlaceBet { bet: PredictionBet },
    /// Store a bet as `Pending` before MakePrediction is sent. Boxed: the record is much
    /// larger than the other variants.
    RecordPrediction(Box<PredictionRecord>),
    /// Remove the stored `Pending` bet of an event Twitch refused.
    DeletePrediction { event_id: String },
    /// Store a bet's result. `source` says whether `points_won` is Twitch's exact payout.
    SettlePrediction { event_id: String, result: BetResult, points_won: i64, at: DateTime<Utc>, source: PayoutSource },
    /// Turn PENDING bets placed before `placed_before` into UNKNOWN.
    ExpirePredictions { placed_before: DateTime<Utc> },
    /// Store a balance and a history point.
    RecordBalance(BalanceRecord),
    /// Store a `points-earned` event.
    RecordPointsEvent(PointsEventRecord),
    /// Write one log line.
    Log { level: LogLevel, message: String },
}

impl PointsAction {
    pub(crate) fn info(message: impl Into<String>) -> Self {
        Self::Log { level: LogLevel::Info, message: message.into() }
    }

    pub(crate) fn warning(message: impl Into<String>) -> Self {
        Self::Log { level: LogLevel::Warning, message: message.into() }
    }

    pub(crate) fn call(message: impl Into<String>) -> Self {
        Self::Log { level: LogLevel::Call, message: message.into() }
    }
}
