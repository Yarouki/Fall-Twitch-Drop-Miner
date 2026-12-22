//! The bet itself: the due timer, the fresh balance, MakePrediction.

use chrono::{DateTime, Utc};
use fall_model::points::{
    BetDiagnostics, BetResult, MarketEntry, PayoutSource, PredictionBet, PredictionRecord, PredictionStatus,
};
use fall_model::{FallError, PointsSettings};

use super::{OpenPrediction, PredictionBook, describe, settled, skip, strategy_name};
use crate::action::PointsAction;
use crate::sizing::bet_amount;
use crate::strategy::{Choice, SkipReason, choose};

impl PredictionBook {
    /// The scheduled time arrived. Goes on only when the latest status is ACTIVE, because a
    /// streamer can lock a prediction early; then asks for a fresh balance.
    pub fn on_bet_due(&mut self, event_id: &str, _now: DateTime<Utc>) -> Vec<PointsAction> {
        let Some(open) = self.open.get_mut(event_id) else {
            return vec![gone(event_id)];
        };
        // A timer that was cancelled but fired anyway finds no scheduled time.
        if open.bet_at.take().is_none() || open.placed.is_some() || self.decided.contains(event_id) {
            return Vec::new();
        }
        if open.event.status != PredictionStatus::Active {
            self.decided.insert(event_id.to_owned());
            return vec![skip(open, SkipReason::NotActive)];
        }
        vec![PointsAction::FetchBetBalance { event_id: event_id.to_owned(), login: open.channel_login.clone() }]
    }

    /// A fresh balance for a due bet: minimum-balance gate, strategy, amount, then the
    /// `Pending` record and PlaceBet, in that order, so a crash while MakePrediction runs
    /// leaves a row that keeps the next start from betting again. `transaction_id` comes
    /// from the caller (a new uuid v4; a transport retry reuses it). Marks the event decided.
    pub fn on_bet_balance(
        &mut self,
        event_id: &str,
        balance: Option<i64>,
        transaction_id: String,
        settings: &PointsSettings,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        let Some(open) = self.open.get_mut(event_id) else {
            return vec![gone(event_id)];
        };
        // A bet in flight or a verdict already given means this answer is a repeat. The
        // decided set is not the test here: a lock during the read marks the event decided,
        // and that case still needs its skip line.
        if open.placed.is_some() || open.skip.is_some() {
            return Vec::new();
        }
        self.decided.insert(event_id.to_owned());
        let (index, diagnostics, amount) = match decide(open, balance, settings) {
            Ok(verdict) => verdict,
            Err(reason) => return vec![skip(open, reason)],
        };
        let record = build_record(open, index, diagnostics, amount, settings, transaction_id, now);
        let bet = PredictionBet {
            event_id: event_id.to_owned(),
            outcome_id: record.outcome_id.clone(),
            points: amount,
            transaction_id: record.transaction_id.clone(),
        };
        let line = format!(
            "{}: betting {amount} points on \"{}\" ({})",
            describe(open),
            record.outcome_title,
            strategy_name(record.strategy)
        );
        open.placed = Some(record.clone());
        vec![PointsAction::RecordPrediction(Box::new(record)), PointsAction::PlaceBet { bet }, PointsAction::info(line)]
    }

    /// MakePrediction finished. Success awaits the result of the stored `Pending` bet. A
    /// refusal removes the stored bet, because no points were taken. An answer that says neither
    /// keeps it pending, because Twitch may have taken it; a result or the 24 hour sweep
    /// settles it. The event is forgotten from `open` either way.
    pub fn on_bet_placed(
        &mut self,
        event_id: &str,
        outcome: Result<(), FallError>,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        // Only an answer for a bet in flight counts; a stray one leaves a scheduled bet alone.
        if self.open.get(event_id).is_none_or(|open| open.placed.is_none()) {
            return Vec::new();
        }
        let Some(mut open) = self.open.remove(event_id) else { return Vec::new() };
        self.decided.insert(event_id.to_owned());
        let Some(record) = open.placed.take() else { return Vec::new() };
        match outcome {
            Err(error) if bet_refused(&error) => {
                return vec![
                    PointsAction::DeletePrediction { event_id: event_id.to_owned() },
                    PointsAction::warning(format!("{}: the bet failed: {error}", describe(&open))),
                ];
            }
            Err(error) => {
                return vec![PointsAction::warning(format!(
                    "{}: Twitch gave no clear answer to the bet ({error}); it stays pending until a result \
                     arrives or a day passes",
                    describe(&open)
                ))];
            }
            Ok(()) => {}
        }
        let mut actions =
            vec![PointsAction::info(format!("{}: bet of {} points placed", describe(&open), record.points_bet))];
        // The prediction may have ended while MakePrediction ran.
        match crate::settle::settle_from_event(&record, &open.event) {
            Some((result, points_won)) => {
                actions.extend(settled(&record, result, points_won, now, PayoutSource::Estimated))
            }
            None => {
                self.awaiting.insert(event_id.to_owned(), record);
            }
        }
        actions
    }
}

/// No bet exists: Twitch answered MakePrediction and said no, or the bet was never sent
/// because its row could not be stored. A timeout, a network failure, an unreadable answer
/// or a GraphQL error (which can be a retry that ran out) leaves that open: the bet may have
/// been taken.
fn bet_refused(error: &FallError) -> bool {
    match error {
        FallError::PredictionRejected(_)
        | FallError::Unauthorized
        | FallError::InvalidToken(_)
        | FallError::NotSignedIn
        | FallError::Store(_) => true,
        FallError::HttpStatus { status, .. } => (400..500).contains(status),
        _ => false,
    }
}

/// The gates in order (betting on, prediction open, balance known and high enough), then the
/// strategy and the amount.
fn decide(
    open: &OpenPrediction,
    balance: Option<i64>,
    settings: &PointsSettings,
) -> Result<(usize, BetDiagnostics, i64), SkipReason> {
    if !settings.make_predictions {
        return Err(SkipReason::BettingOff);
    }
    if open.event.status != PredictionStatus::Active {
        return Err(SkipReason::NotActive);
    }
    let balance = balance.ok_or(SkipReason::BalanceUnknown)?;
    if balance < settings.bet_minimum_points {
        return Err(SkipReason::BalanceBelowMinimum { balance, minimum: settings.bet_minimum_points });
    }
    let (index, diagnostics) = match choose(settings.bet_strategy, &open.event.outcomes, settings.bet_percentage_gap) {
        Choice::Bet { index, diagnostics } => (index, diagnostics),
        Choice::Skip(reason) => return Err(reason),
    };
    match bet_amount(settings.bet_strategy, balance, settings, diagnostics.stake_fraction) {
        0 => Err(SkipReason::AmountTooSmall),
        amount => Ok((index, diagnostics, amount)),
    }
}

fn build_record(
    open: &OpenPrediction,
    index: usize,
    diagnostics: BetDiagnostics,
    amount: i64,
    settings: &PointsSettings,
    transaction_id: String,
    now: DateTime<Utc>,
) -> PredictionRecord {
    let outcomes = &open.event.outcomes;
    let chosen = &outcomes[index];
    let total: i64 = outcomes.iter().map(|outcome| outcome.total_points.max(0)).sum();
    let mut pool = (total, chosen.total_points.max(0));
    // Same rule as the payout estimate: a pool that lacks the stake gets it added.
    if pool.1 < amount {
        pool = (pool.0 + amount, pool.1 + amount);
    }
    PredictionRecord {
        event_id: open.event.id.clone(),
        channel_id: open.event.channel_id.clone(),
        channel_login: open.channel_login.clone(),
        title: open.event.title.clone(),
        strategy: settings.bet_strategy,
        outcome_id: chosen.id.clone(),
        outcome_title: chosen.title.clone(),
        points_bet: amount,
        result: BetResult::Pending,
        points_won: 0,
        placed_at: now,
        settled_at: None,
        diagnostics,
        market: outcomes
            .iter()
            .map(|outcome| MarketEntry {
                id: outcome.id.clone(),
                users: outcome.total_users,
                points: outcome.total_points,
            })
            .collect(),
        payout: if pool.1 > 0 { pool.0 as f64 / pool.1 as f64 } else { 0.0 },
        voters: outcomes.iter().map(|outcome| outcome.total_users.max(0)).sum(),
        transaction_id,
    }
}

fn gone(event_id: &str) -> PointsAction {
    PointsAction::info(format!("prediction {event_id} was locked or resolved before its bet, no bet placed"))
}
