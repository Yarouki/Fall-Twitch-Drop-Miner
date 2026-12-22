//! [`PointsState`]: the points logic's whole state, owned by the engine actor.

use chrono::{DateTime, Utc};
use fall_model::PointsSettings;
use fall_model::points::{ChannelPointsContext, PointsEarned, PredictionEvent, PredictionResult, PredictionUpdateKind};

use crate::action::PointsAction;
use crate::book::{PredictionBook, WatchedChannel};
use crate::chest::ChestPoller;
use crate::consts::EXPIRE_SWEEP_INTERVAL;
use crate::delta;
use crate::ledger::PointsLedger;

/// Points state. Every method is pure and returns the actions to run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointsState {
    pub watched: Option<WatchedChannel>,
    pub ledger: PointsLedger,
    pub chest: ChestPoller,
    pub book: PredictionBook,
    /// When the stale sweep last ran; `None` until the first tick.
    pub last_sweep: Option<DateTime<Utc>>,
}

impl PointsState {
    /// The engine started watching another channel (drops or idle), or stopped watching.
    /// Restarts the chest schedule and lets the book forget the old channel's events.
    pub fn on_watch_changed(
        &mut self,
        watched: Option<WatchedChannel>,
        display_name: &str,
        _now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        let watched = watched.map(|channel| WatchedChannel { login: channel.login.to_lowercase(), ..channel });
        if let Some(channel) = &watched {
            self.ledger.remember_channel(&channel.channel_id, &channel.login, display_name);
        }
        if watched == self.watched {
            return Vec::new();
        }
        let mut actions = Vec::new();
        if let Some(old) = self.watched.take() {
            actions.extend(self.book.on_channel_left(&old.channel_id));
        }
        self.chest.watch(watched.as_ref().map(|channel| channel.channel_id.clone()));
        self.watched = watched;
        actions
    }

    /// Periodic tick (every 5 s from the actor): a due chest poll, and the stale sweep at
    /// most every `EXPIRE_SWEEP_INTERVAL` (the first tick after start runs it).
    pub fn tick(&mut self, settings: &PointsSettings, now: DateTime<Utc>) -> Vec<PointsAction> {
        let mut actions = Vec::new();
        if self.last_sweep.is_none_or(|last| now - last >= delta(EXPIRE_SWEEP_INTERVAL)) {
            self.last_sweep = Some(now);
            actions.extend(self.book.sweep(now));
        }
        if settings.claim_chests
            && self.chest.due(now)
            && let Some(watched) = &self.watched
        {
            self.chest.started(now);
            actions.push(PointsAction::PollChannel {
                channel_id: watched.channel_id.clone(),
                login: watched.login.clone(),
            });
        }
        actions
    }

    /// `claim-available` from the user topic: claim at once when `claim_chests` is on.
    pub fn on_claim_available(
        &mut self,
        channel_id: &str,
        claim_id: &str,
        settings: &PointsSettings,
    ) -> Vec<PointsAction> {
        if !settings.claim_chests {
            return Vec::new();
        }
        self.claim_chest(channel_id, claim_id)
    }

    /// ClaimCommunityPoints finished. Success notes the chest and polls for the balance;
    /// failure logs a warning (never swallowed silently).
    pub fn on_chest_claimed(
        &mut self,
        channel_id: &str,
        outcome: Result<(), String>,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        let label = self.ledger.label(channel_id);
        if let Err(message) = outcome {
            // Forget the claim, so the next poll may try this chest again.
            self.chest.last_claim_id = None;
            return vec![PointsAction::warning(format!("claiming the bonus chest on {label} failed: {message}"))];
        }
        self.ledger.chest_claimed(channel_id, now);
        let mut actions = vec![PointsAction::info(format!("claimed a bonus chest on {label}"))];
        let is_watched = self.chest.channel_id.as_deref() == Some(channel_id);
        if is_watched
            && !self.chest.in_flight
            && let Some(watched) = &self.watched
        {
            self.chest.started(now);
            actions.push(PointsAction::PollChannel {
                channel_id: watched.channel_id.clone(),
                login: watched.login.clone(),
            });
        }
        actions
    }

    /// ChannelPointsContext finished: apply the balance; claim `available_claim_id` when
    /// `claim_chests` is on.
    pub fn on_context(
        &mut self,
        channel_id: &str,
        outcome: Result<ChannelPointsContext, String>,
        settings: &PointsSettings,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        // An answer for a channel no longer watched must not free the current poll.
        if self.chest.channel_id.as_deref() == Some(channel_id) {
            self.chest.finished();
        }
        let context = match outcome {
            Ok(context) => context,
            Err(message) => return vec![self.balance_read_failed(channel_id, &message)],
        };
        // Key by the channel that was asked about, whatever ID the answer echoes.
        let context = ChannelPointsContext { channel_id: channel_id.to_owned(), ..context };
        let mut actions = self.ledger.apply_context(&context, now);
        if settings.claim_chests
            && let Some(claim_id) = &context.available_claim_id
        {
            actions.extend(self.claim_chest(channel_id, claim_id));
        }
        actions
    }

    /// The points settings changed. Turning betting on reaches the
    /// open predictions of the watched channel at once.
    pub fn on_settings_changed(&mut self, settings: &PointsSettings, now: DateTime<Utc>) -> Vec<PointsAction> {
        self.book.on_settings_changed(settings, now)
    }

    /// `points-earned` from the user topic.
    pub fn on_points_earned(&mut self, earned: &PointsEarned) -> Vec<PointsAction> {
        self.ledger.apply_earned(earned)
    }

    /// `points-spent` from the user topic.
    pub fn on_points_spent(&mut self, channel_id: &str, balance: i64, now: DateTime<Utc>) -> Vec<PointsAction> {
        self.ledger.apply_spent(channel_id, balance, now)
    }

    /// A `predictions-channel-v1` message.
    pub fn on_prediction(
        &mut self,
        kind: PredictionUpdateKind,
        event: PredictionEvent,
        settings: &PointsSettings,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        self.book.on_event(kind, event, self.watched.as_ref(), settings, now)
    }

    /// A `prediction-result` from the user topic.
    pub fn on_prediction_result(&mut self, result: &PredictionResult, now: DateTime<Utc>) -> Vec<PointsAction> {
        self.book.on_result(result, now)
    }

    /// A scheduled bet is due.
    pub fn on_bet_due(&mut self, event_id: &str, now: DateTime<Utc>) -> Vec<PointsAction> {
        self.book.on_bet_due(event_id, now)
    }

    /// The fresh balance for a due bet arrived. `transaction_id` is a new uuid v4 from the
    /// caller. When the read fails, the balance Fall already knows is used instead; it is at
    /// most one poll period old.
    pub fn on_bet_balance(
        &mut self,
        event_id: &str,
        outcome: Result<ChannelPointsContext, String>,
        transaction_id: String,
        settings: &PointsSettings,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        let channel_id = self.book.open.get(event_id).map(|open| open.event.channel_id.clone());
        let mut actions = Vec::new();
        let balance = match (outcome, channel_id) {
            (Ok(context), Some(channel_id)) => {
                let context = ChannelPointsContext { channel_id, ..context };
                actions.extend(self.ledger.apply_context(&context, now));
                context.balance
            }
            // The event is gone; the book logs that and places nothing.
            (Ok(context), None) => context.balance,
            (Err(message), Some(channel_id)) => {
                actions.push(self.balance_read_failed(&channel_id, &message));
                self.ledger.balance(&channel_id)
            }
            (Err(message), None) => {
                actions.push(PointsAction::warning(format!(
                    "reading the balance for prediction {event_id} failed: {message}"
                )));
                None
            }
        };
        actions.extend(self.book.on_bet_balance(event_id, balance, transaction_id, settings, now));
        actions
    }

    /// MakePrediction finished.
    pub fn on_bet_placed(
        &mut self,
        event_id: &str,
        outcome: Result<(), fall_model::FallError>,
        now: DateTime<Utc>,
    ) -> Vec<PointsAction> {
        self.book.on_bet_placed(event_id, outcome, now)
    }

    fn claim_chest(&mut self, channel_id: &str, claim_id: &str) -> Vec<PointsAction> {
        if channel_id.is_empty() || claim_id.is_empty() || self.chest.last_claim_id.as_deref() == Some(claim_id) {
            return Vec::new();
        }
        self.chest.last_claim_id = Some(claim_id.to_owned());
        vec![PointsAction::ClaimChest { channel_id: channel_id.to_owned(), claim_id: claim_id.to_owned() }]
    }

    fn balance_read_failed(&self, channel_id: &str, message: &str) -> PointsAction {
        PointsAction::warning(format!(
            "reading the channel points of {} failed: {message}",
            self.ledger.label(channel_id)
        ))
    }
}
