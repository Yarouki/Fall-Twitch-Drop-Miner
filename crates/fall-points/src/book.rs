//! Open predictions and their bets.

mod bet;

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use fall_model::points::{
    BetResult, PayoutSource, PredictionEvent, PredictionRecord, PredictionResult, PredictionResultKind,
    PredictionStatus, PredictionUpdateKind,
};
use fall_model::{BetStrategy, PointsSettings};

use crate::action::PointsAction;
use crate::consts::STALE_PENDING_AFTER;
use crate::delta;
use crate::settle::{settle_from_event, settle_from_result};
use crate::strategy::SkipReason;
use crate::timing::bet_delay;

/// A prediction Fall saw on the watched channel.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenPrediction {
    /// Latest copy; `event-updated` replaces it so the bet reads fresh totals.
    pub event: PredictionEvent,
    pub channel_login: String,
    /// When the scheduled bet fires.
    pub bet_at: Option<DateTime<Utc>>,
    /// Why no bet is scheduled or placed.
    pub skip: Option<SkipReason>,
    /// The bet while MakePrediction runs. On success it moves to
    /// [`PredictionBook::awaiting`] and the event leaves `open`.
    pub placed: Option<PredictionRecord>,
}

/// The watched channel, as the betting gate sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedChannel {
    pub channel_id: String,
    pub login: String,
}

/// Every open prediction plus the bets awaiting a result, keyed by event ID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PredictionBook {
    pub open: HashMap<String, OpenPrediction>,
    /// Placed bets whose result has not arrived, kept 24 h after the bet.
    pub awaiting: HashMap<String, PredictionRecord>,
    /// Events already decided this session (bet placed, bet failed, or skipped at bet
    /// time). A later `event-updated` for one of them never schedules again, so one
    /// prediction gets at most one bet.
    pub decided: HashSet<String>,
}

impl PredictionBook {
    /// A `predictions-channel-v1` message. `Created` (or the first `Updated` with status
    /// ACTIVE for an event not in `open`, `awaiting` or `decided`) on the watched channel
    /// schedules one bet when betting is on, logging the skip reason otherwise. `Updated`
    /// replaces the stored copy; any status other than ACTIVE cancels a scheduled bet;
    /// RESOLVED or CANCELED settles a placed bet from the event when the user topic has not,
    /// then forgets the event.
    pub fn on_event(
        &mut self,
        kind: PredictionUpdateKind,
        event: PredictionEvent,
        watched: Option<&WatchedChannel>,
        settings: &PointsSettings,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        if event.id.is_empty() {
            return Vec::new();
        }
        if self.awaiting.contains_key(&event.id) {
            return self.settle_awaited(&event, now);
        }
        if self.open.contains_key(&event.id) {
            return self.update_open(kind, event);
        }
        let opens = matches!(kind, PredictionUpdateKind::Created | PredictionUpdateKind::Updated)
            && event.status == PredictionStatus::Active;
        if !opens || self.decided.contains(&event.id) {
            return Vec::new();
        }
        // Fall bets on the watched channel only.
        match watched {
            Some(watched) if watched.channel_id == event.channel_id => {
                self.open_prediction(event, &watched.login, settings, now)
            }
            _ => vec![PointsAction::call(format!(
                "prediction \"{}\" skipped: {}",
                event.title,
                SkipReason::NotWatchedChannel
            ))],
        }
    }

    /// A `prediction-result` from the user topic settles the awaited bet exactly. For an
    /// event not in `awaiting` (placed before a restart, or already settled from the channel
    /// topic) it still emits `SettlePrediction` marked `Exact`: the store changes PENDING or
    /// UNKNOWN rows, and on a WIN row it replaces the channel topic's estimated payout.
    pub fn on_result(&mut self, result: &PredictionResult, now: DateTime<Utc>) -> Vec<PointsAction> {
        if result.event_id.is_empty() {
            return Vec::new();
        }
        self.decided.insert(result.event_id.clone());
        if let Some(record) = self.awaiting.remove(&result.event_id) {
            let (outcome, points_won) = settle_from_result(&record, result);
            return settled(&record, outcome, points_won, now, PayoutSource::Exact);
        }
        let (outcome, points_won) = match (result.kind, result.points_won) {
            (PredictionResultKind::Win, Some(points)) => (BetResult::Win, points),
            (PredictionResultKind::Win, None) => {
                return vec![PointsAction::warning(format!(
                    "prediction {} was won, but Twitch sent no payout; the 24 hour sweep marks it unknown",
                    result.event_id
                ))];
            }
            (PredictionResultKind::Lose, _) => (BetResult::Lose, 0),
            (PredictionResultKind::Refund, points) => (BetResult::Refunded, points.unwrap_or(0)),
        };
        vec![
            PointsAction::SettlePrediction {
                event_id: result.event_id.clone(),
                result: outcome,
                points_won,
                at: now,
                source: PayoutSource::Exact,
            },
            PointsAction::info(format!(
                "prediction {} settled from the user topic: {}, {points_won} points back",
                result.event_id,
                result_name(outcome)
            )),
        ]
    }

    /// Bets stored by an earlier session (the engine reads them at start). Every one counts
    /// as decided, so a prediction still open after a restart is not bet on a second time;
    /// PENDING ones await their result again, so the channel topic and the stake are at hand.
    pub fn remember_bets(&mut self, records: &[PredictionRecord]) {
        for record in records {
            self.decided.insert(record.event_id.clone());
            if record.result == BetResult::Pending {
                self.awaiting.insert(record.event_id.clone(), record.clone());
            }
        }
    }

    /// The points settings changed. Turning betting on schedules the open predictions that
    /// were skipped only because betting was off and still take bets.
    pub fn on_settings_changed(&mut self, settings: &PointsSettings, now: DateTime<Utc>) -> Vec<PointsAction> {
        if !settings.make_predictions {
            return Vec::new();
        }
        let mut waiting: Vec<String> = self
            .open
            .iter()
            .filter(|(id, open)| {
                open.skip == Some(SkipReason::BettingOff)
                    && open.event.status == PredictionStatus::Active
                    && open.placed.is_none()
                    && !self.decided.contains(*id)
            })
            .map(|(id, _)| id.clone())
            .collect();
        waiting.sort();
        let mut actions = Vec::new();
        for id in waiting {
            if let Some(open) = self.open.get_mut(&id) {
                open.skip = None;
                actions.extend(schedule(open, settings, now));
            }
        }
        actions
    }

    /// The watched channel changed: forget its open events without bets and cancel their
    /// scheduled bets. Awaited bets stay, because their result arrives on the user topic.
    pub fn on_channel_left(&mut self, channel_id: &str) -> Vec<PointsAction> {
        let mut leaving: Vec<String> = self
            .open
            .iter()
            .filter(|(_, open)| open.event.channel_id == channel_id && open.placed.is_none())
            .map(|(id, _)| id.clone())
            .collect();
        leaving.sort();
        let mut actions = Vec::new();
        for id in leaving {
            let Some(open) = self.open.remove(&id) else { continue };
            if open.bet_at.is_some() {
                actions.push(PointsAction::CancelBet { event_id: id });
                actions.push(PointsAction::info(format!(
                    "{}: scheduled bet cancelled, the channel is no longer watched",
                    describe(&open)
                )));
            }
        }
        actions
    }

    /// Drops awaited bets older than 24 h and returns `ExpirePredictions` so the store turns
    /// PENDING rows older than 24 h into UNKNOWN (also those from before a restart). Open
    /// events created more than 24 h ago are forgotten too, so a missed result cannot keep
    /// them in memory for good.
    pub fn sweep(&mut self, now: DateTime<Utc>) -> Vec<PointsAction> {
        let cutoff = now.checked_sub_signed(delta(STALE_PENDING_AFTER)).unwrap_or(now);
        let mut expired: Vec<PredictionRecord> =
            self.awaiting.values().filter(|record| record.placed_at < cutoff).cloned().collect();
        expired.sort_by(|a, b| a.event_id.cmp(&b.event_id));
        let mut actions = Vec::new();
        for record in expired {
            self.awaiting.remove(&record.event_id);
            actions.push(PointsAction::info(format!(
                "prediction \"{}\" on {}: no result within 24 hours, marked unknown",
                record.title, record.channel_login
            )));
        }
        self.open
            .retain(|_, open| open.placed.is_some() || open.event.created_at.is_none_or(|created| created >= cutoff));
        actions.push(PointsAction::ExpirePredictions { placed_before: cutoff });
        actions
    }

    fn open_prediction(
        &mut self,
        event: PredictionEvent,
        login: &str,
        settings: &PointsSettings,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        let mut open =
            OpenPrediction { event, channel_login: login.to_owned(), bet_at: None, skip: None, placed: None };
        let actions = if settings.make_predictions {
            schedule(&mut open, settings, now)
        } else {
            vec![skip(&mut open, SkipReason::BettingOff)]
        };
        self.open.insert(open.event.id.clone(), open);
        actions
    }

    fn update_open(&mut self, kind: PredictionUpdateKind, event: PredictionEvent) -> Vec<PointsAction> {
        let id = event.id.clone();
        let ends = event.status.is_final() || kind == PredictionUpdateKind::Ended;
        let takes_bets = event.status == PredictionStatus::Active
            && !matches!(kind, PredictionUpdateKind::Locked | PredictionUpdateKind::Ended);
        let Some(open) = self.open.get_mut(&id) else { return Vec::new() };
        open.event = event;
        let mut actions = Vec::new();
        if !takes_bets {
            // A streamer can lock a prediction early. The scheduled bet is dropped as soon as
            // the status says so, because Twitch would refuse it.
            if open.bet_at.take().is_some() {
                actions.push(PointsAction::CancelBet { event_id: id.clone() });
                actions.push(PointsAction::info(format!("{} locked before the scheduled bet fired", describe(open))));
                open.skip = Some(SkipReason::NotActive);
            }
            self.decided.insert(id.clone());
        }
        // A bet still in flight keeps its entry, so its answer can settle it at once.
        if ends && open.placed.is_none() {
            self.open.remove(&id);
        }
        actions
    }

    fn settle_awaited(&mut self, event: &PredictionEvent, now: DateTime<Utc>) -> Vec<PointsAction> {
        let Some((outcome, points_won)) =
            self.awaiting.get(&event.id).and_then(|record| settle_from_event(record, event))
        else {
            return Vec::new();
        };
        let Some(record) = self.awaiting.remove(&event.id) else { return Vec::new() };
        settled(&record, outcome, points_won, now, PayoutSource::Estimated)
    }
}

/// Sets the bet timer, counted back from the lock.
fn schedule(open: &mut OpenPrediction, settings: &PointsSettings, now: DateTime<Utc>) -> Vec<PointsAction> {
    let delay = bet_delay(open.event.window_seconds, open.event.created_at, settings.bet_delay_seconds, now);
    let Some(at) = now.checked_add_signed(delta(delay)) else {
        return vec![skip(open, SkipReason::TimeOutOfRange)];
    };
    open.bet_at = Some(at);
    vec![
        PointsAction::ScheduleBet { event_id: open.event.id.clone(), at },
        PointsAction::info(format!("{}: betting in {:.1} s", describe(open), delay.as_secs_f64())),
    ]
}

/// The store write and the log line for a settled bet.
fn settled(
    record: &PredictionRecord,
    result: BetResult,
    points_won: i64,
    now: DateTime<Utc>,
    source: PayoutSource,
) -> Vec<PointsAction> {
    vec![
        PointsAction::SettlePrediction { event_id: record.event_id.clone(), result, points_won, at: now, source },
        PointsAction::info(format!(
            "prediction \"{}\" on {} settled: {}, {points_won} points back for a bet of {}",
            record.title,
            record.channel_login,
            result_name(result),
            record.points_bet
        )),
    ]
}

/// Records why no bet is placed and returns its log line.
fn skip(open: &mut OpenPrediction, reason: SkipReason) -> PointsAction {
    let line = PointsAction::info(format!("{} skipped: {reason}", describe(open)));
    open.skip = Some(reason);
    line
}

fn describe(open: &OpenPrediction) -> String {
    format!("prediction \"{}\" on {}", open.event.title, open.channel_login)
}

/// Names as Twitch and the UI write them.
fn strategy_name(strategy: BetStrategy) -> &'static str {
    match strategy {
        BetStrategy::Value => "VALUE",
        BetStrategy::Smart => "SMART",
        BetStrategy::Percentage => "PERCENTAGE",
        BetStrategy::HighOdds => "HIGH_ODDS",
        BetStrategy::MostVoted => "MOST_VOTED",
    }
}

fn result_name(result: BetResult) -> &'static str {
    match result {
        BetResult::Pending => "PENDING",
        BetResult::Win => "WIN",
        BetResult::Lose => "LOSE",
        BetResult::Refunded => "REFUNDED",
        BetResult::Unknown => "UNKNOWN",
    }
}
