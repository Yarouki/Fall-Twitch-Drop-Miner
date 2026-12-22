//! Events, their effects, side jobs, the 5 s tick and points actions.

use std::collections::HashSet;
use std::time::Duration;

use fall_model::dto::WatchMode;
use fall_model::store::ClaimRecord;
use fall_model::{FallError, LogLevel, PubSubEvent, Result, WatchBeat, WatchTarget};
use fall_points::PointsAction;

use super::{Actor, JobKind, store_call};
use crate::ahead;
use crate::command::Reply;
use crate::consts::{CLAIM_BEAT_DELAY, HEARTBEAT_GAP, IDLE_STALE_AFTER, REFUSED_COOLDOWN};
use crate::events::{self, Effect};
use crate::jobs::idle::{self, IdleAnswer, IdlePurpose};
use crate::jobs::points::{self as points_jobs, PointsJobOutcome};
use crate::jobs::{JobResult, live};

fn reached(since: chrono::DateTime<chrono::Utc>, now: chrono::DateTime<chrono::Utc>, period: Duration) -> bool {
    (now - since).to_std().is_ok_and(|gone| gone >= period)
}

impl Actor {
    pub(super) async fn on_pubsub_event(&mut self, event: PubSubEvent) {
        let now = self.now();
        let effects = events::on_event(&mut self.state, event, now);
        self.run_effects(effects).await;
    }

    pub(super) async fn run_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            self.run_effect(effect).await;
        }
    }

    async fn run_effect(&mut self, effect: Effect) {
        let api = self.state.session.as_ref().map(|s| s.api.clone());
        let generation = self.state.generation;
        match effect {
            Effect::Kick => self.kick(),
            Effect::ForceRefresh => {
                self.request_refresh();
                self.kick();
            }
            Effect::ConfirmOnline { channel_id, login, delay } => {
                let Some(api) = api else { return };
                let id = channel_id.clone();
                let handle = self.spawn_job(JobKind::Confirm, async move {
                    let outcome = live::confirm_online(api, login, delay).await;
                    JobResult::OnlineConfirmed { generation, channel_id: id, outcome }
                });
                self.confirm_jobs.insert(channel_id, handle);
            }
            Effect::ClaimFromWebsocket { drop_id, claim_id } => {
                let (Some(api), Some(guard)) = (api, self.state.pending_claims.remove(&drop_id)) else { return };
                self.spawn_job(JobKind::WebsocketClaim, async move {
                    let outcome = live::claim(api, claim_id).await;
                    // The guard lives in the job: an abort or a failed claim releases the drop.
                    if matches!(outcome, Ok(true)) {
                        guard.commit();
                    }
                    JobResult::WebsocketClaimed { generation, drop_id, outcome }
                });
            }
            Effect::DeleteNotification { id } => {
                let Some(api) = api else { return };
                self.spawn_job(JobKind::Notification, async move {
                    JobResult::NotificationDeleted { generation, outcome: live::delete_notification(api, id).await }
                });
            }
            Effect::BeatAfterClaim { channel_id } => self.beat_after_claim(channel_id),
            Effect::StoreClaim(record) => self.store_claim(&record).await,
            Effect::SyncTopics => self.sync_topics(),
            Effect::Points(action) => self.run_points_actions(vec![action]).await,
            Effect::Log { level, message } => self.log(level, message),
        }
    }

    /// One beat `CLAIM_BEAT_DELAY` after a websocket claim, only while the same channel is
    /// watched: a change of channel or a stop aborts it.
    fn beat_after_claim(&mut self, channel_id: String) {
        let Some(api) = self.state.session.as_ref().map(|s| s.api.clone()) else { return };
        let Some(watch) = self.state.watch.as_ref().filter(|w| w.channel.id == channel_id) else { return };
        if self.state.stopped {
            return;
        }
        let target = WatchTarget::of(&watch.channel);
        self.log(LogLevel::Call, "sending a watch payload after the claim so the next drop starts");
        if let Some((_, previous)) = self.claim_beat.take() {
            previous.abort();
        }
        let generation = self.state.generation;
        let id = channel_id.clone();
        let handle = self.spawn_job(JobKind::ClaimBeat, async move {
            let outcome = live::beat(api, target, Some(CLAIM_BEAT_DELAY)).await;
            JobResult::Beat { generation, channel_id: id, outcome }
        });
        self.claim_beat = Some((channel_id, handle));
    }

    /// Claims a stale job already made at Twitch still get their row.
    pub(super) async fn store_stale_claims(&mut self, result: &JobResult) {
        let now = self.now();
        let records: Vec<ClaimRecord> = match result {
            JobResult::Refreshed { outcome: Ok(outcome), .. } => outcome.claimed.clone(),
            JobResult::WebsocketClaimed { drop_id, outcome: Ok(true), .. } => {
                crate::claims::claim_record(&self.state.inventory, drop_id, &self.state.reward_images, now)
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        };
        for record in &records {
            self.store_claim(record).await;
        }
    }

    /// Asks for a refresh on the next step, even when one is running now.
    pub(super) fn request_refresh(&mut self) {
        self.state.last_refresh = fall_model::time::zero_time();
        self.refresh_requested = true;
    }

    pub(super) async fn store_claim(&mut self, record: &ClaimRecord) {
        if let Err(error) = store_call(self.deps.store.insert_claim(record)).await {
            self.log(LogLevel::Warning, format!("could not store the claim of {}: {error}", record.drop_name));
        }
    }

    pub(super) async fn on_side_done(&mut self, kind: JobKind, result: JobResult) {
        // The result is applied first, so a refused claim or bet is still released and
        // recorded; then the engine signs out like a refused step does.
        let token_refused = result.rejects_token();
        self.apply_side_result(kind, result).await;
        if token_refused && self.state.session.is_some() {
            self.sign_out_rejected().await;
        }
    }

    async fn apply_side_result(&mut self, kind: JobKind, result: JobResult) {
        let now = self.now();
        match result {
            JobResult::Beat { channel_id, outcome, .. } => self.on_side_beat(kind, &channel_id, outcome),
            JobResult::OnlineConfirmed { channel_id, outcome, .. } => {
                let effects =
                    events::on_online_confirmed(&mut self.state, &channel_id, outcome.map_err(|e| e.to_string()), now);
                self.run_effects(effects).await;
            }
            JobResult::WebsocketClaimed { drop_id, outcome, .. } => {
                let effects =
                    events::on_websocket_claimed(&mut self.state, &drop_id, outcome.map_err(|e| e.to_string()), now);
                self.run_effects(effects).await;
            }
            JobResult::NotificationDeleted { outcome: Err(error), .. } => {
                self.log(LogLevel::Warning, format!("could not delete the notification: {error}"));
            }
            JobResult::IdleChecked { purpose: IdlePurpose::Next, outcome, .. } => self.on_idle_next(outcome),
            JobResult::IdleChecked { purpose: IdlePurpose::ByHand { login }, outcome, .. } => {
                self.on_started_by_hand(&login, outcome);
            }
            JobResult::IdleChecked { outcome, .. } => self.on_idle_stale(outcome),
            JobResult::Points { outcome, .. } => self.on_points_job(outcome).await,
            JobResult::BetDue { event_id, .. } => {
                self.bet_timers.remove(&event_id);
                let actions = self.state.points.on_bet_due(&event_id, now);
                self.run_points_actions(actions).await;
            }
            _ => {}
        }
    }

    /// Logs each segment host the beats reached for the first time this session, so the
    /// log shows which CDN hosts watch traffic goes to.
    pub(super) fn report_segment_hosts(&self) {
        let Some(session) = &self.state.session else { return };
        for host in session.api.new_segment_hosts() {
            self.log(LogLevel::Call, format!("watch segments come from {host}"));
        }
    }

    fn on_side_beat(&mut self, kind: JobKind, channel_id: &str, outcome: Result<WatchBeat>) {
        self.report_segment_hosts();
        let name = self.state.tracked.get(channel_id).map_or_else(|| channel_id.to_owned(), |c| c.display_name.clone());
        if kind == JobKind::ClaimBeat {
            // An older beat's result must not forget the newer beat still waiting.
            if self.claim_beat.as_ref().is_some_and(|(_, handle)| handle.is_finished()) {
                self.claim_beat = None;
            }
            match outcome {
                Ok(beat) => {
                    self.state.last_heartbeat = self.now();
                    self.count_watch_time(channel_id);
                    live::log_beat(&self.deps.log, &name, &beat);
                }
                Err(error) => {
                    self.log(LogLevel::Warning, format!("watch payload after the claim failed for {name}: {error}"));
                }
            }
            return;
        }
        self.filler_in_flight = false;
        match outcome {
            Ok(beat) => {
                self.count_watch_time(channel_id);
                live::log_beat(&self.deps.log, &name, &beat);
            }
            Err(error) => {
                self.log(LogLevel::Call, format!("watch payload for {name} failed while the miner was busy: {error}"));
                self.note_idle_failure(&error);
            }
        }
    }

    /// An idle beat failed: after `IDLE_STALE_AFTER` of failures one stream check decides
    /// whether the idle list is walked again. This is the backup for a missed stream-down event.
    pub(super) fn note_idle_failure(&mut self, error: &FallError) {
        let now = self.now();
        let Some(watch) = self.state.watch.as_ref().filter(|w| w.mode == WatchMode::Points) else { return };
        let since = *self.state.idle.failing_since.get_or_insert(now);
        if !reached(since, now, IDLE_STALE_AFTER) || self.stale_check.is_some() {
            return;
        }
        let Some(api) = self.state.session.as_ref().map(|s| s.api.clone()) else { return };
        let logins = vec![watch.channel.login.to_lowercase()];
        self.state.idle.failing_since = None;
        // A beat lost on the way says nothing about the channel. Only Twitch's own answer does.
        let refused = matches!(error, FallError::Playlist(_));
        self.stale_check = logins.first().map(|login| (login.clone(), refused));
        let generation = self.state.generation;
        self.spawn_job(JobKind::IdleStale, async move {
            JobResult::IdleChecked { generation, purpose: IdlePurpose::Stale, outcome: idle::check(api, logins).await }
        });
    }

    fn on_idle_stale(&mut self, outcome: Result<IdleAnswer>) {
        let Some((asked, refused)) = self.stale_check.take() else { return };
        let Some(watch) = self.state.watch.clone().filter(|w| w.mode == WatchMode::Points) else { return };
        let login = watch.channel.login.to_lowercase();
        // The watch moved on while the check ran: the answer is about another channel.
        if login != asked {
            return;
        }
        match outcome {
            Err(error) => {
                self.log(LogLevel::Warning, format!("stream check for {} failed: {error}", watch.channel.display_name));
            }
            Ok(answer) if answer.get(&login).is_some_and(|c| c.online) => {
                let now = self.now();
                if refused && ahead::holds(&self.state, now) {
                    // Between drops there is nothing better to do than to go on trying. Here a drop
                    // or another channel waits.
                    let name = &watch.channel.display_name;
                    self.log(LogLevel::Warning, format!("{name} is live but takes no watch beats, leaving it for now"));
                    ahead::set_behind(&mut self.state, &login, REFUSED_COOLDOWN, now);
                    self.state.watch = None;
                    self.state.idle.last_ahead_check = None;
                    self.kick();
                }
            }
            Ok(_) => {
                self.log(LogLevel::Info, format!("{} is offline", watch.channel.display_name));
                self.state.idle.online.insert(login, false);
                self.state.watch = None;
                self.state.idle.last_walk = None;
                self.state.idle.last_ahead_check = None;
                self.kick();
            }
        }
    }

    /// Who waits for the move `purpose`. An answer to a move that a later one replaced is for nobody.
    fn take_points_move(&mut self, purpose: &IdlePurpose) -> Option<Reply<()>> {
        let (_, reply) = self.pending_points_move.take_if(|(pending, _)| pending == purpose)?;
        self.points_move_job = None;
        Some(reply)
    }

    /// A person's stream is live or it is not. A live one also ends a pause.
    fn on_started_by_hand(&mut self, login: &str, outcome: Result<IdleAnswer>) {
        let Some(reply) = self.take_points_move(&IdlePurpose::ByHand { login: login.to_owned() }) else { return };
        let channel = match outcome {
            Ok(mut answer) => answer.remove(login).filter(|channel| channel.online).ok_or(FallError::ChannelOffline),
            Err(error) => Err(error),
        };
        let result = channel.and_then(|channel| {
            if self.state.stopped {
                self.start()?;
            }
            self.log(LogLevel::Info, format!("{} was started by hand", channel.display_name));
            self.state.idle.online.insert(login.to_owned(), true);
            ahead::start_by_hand(&mut self.state, &channel);
            self.watch_idle(channel);
            self.kick();
            Ok(())
        });
        let _ = reply.send(result);
    }

    fn on_idle_next(&mut self, outcome: Result<IdleAnswer>) {
        let Some(reply) = self.take_points_move(&IdlePurpose::Next) else { return };
        let answer = match outcome {
            Ok(answer) => answer,
            Err(error) => {
                let _ = reply.send(Err(error));
                return;
            }
        };
        let list = self.state.points_settings.idle_channels.clone();
        self.note_idle_online(&list, &answer);
        if self.state.watch.as_ref().is_some_and(|w| w.mode == WatchMode::Drops) {
            let _ = reply.send(Err(FallError::MiningDrops));
            return;
        }
        let current =
            self.state.watch.as_ref().filter(|w| w.mode == WatchMode::Points).map(|w| w.channel.login.to_lowercase());
        match fall_points::idle::next_online(&list, current.as_deref(), &answer) {
            Some(channel) => {
                // On the list itself the move holds until the stream ends. A channel that is
                // ahead of the drop for another reason hands that place on.
                let now = self.now();
                if ahead::holds(&self.state, now) && !self.state.points_settings.points_first {
                    ahead::leave_for_drops(&mut self.state);
                    ahead::start_by_hand(&mut self.state, &channel);
                } else {
                    self.state.idle.pick = None;
                }
                self.watch_idle(channel);
                self.state.idle.manual_pick = true;
                self.state.idle.last_walk = Some(self.now());
                self.kick();
                let _ = reply.send(Ok(()));
            }
            None => {
                let _ = reply.send(Err(FallError::NoIdleChannelOnline));
            }
        }
    }

    /// The 5 s tick: the watch time due for the store, the gap filler beat and the points tick.
    pub(super) async fn on_tick(&mut self) {
        let now = self.now();
        self.store_due_watch_time().await;
        if std::mem::take(&mut self.reopen_pubsub) {
            self.open_pubsub();
        }
        let Some(api) = self.state.session.as_ref().map(|s| s.api.clone()) else { return };
        if let Some(watch) = self.state.watch.clone()
            && !self.state.stopped
            && !self.state.beat_in_flight
            && !self.filler_in_flight
            && reached(self.state.last_heartbeat, now, HEARTBEAT_GAP)
        {
            // Set before the beat starts, so a slow beat is not doubled.
            self.state.last_heartbeat = now;
            self.filler_in_flight = true;
            self.filler_started = Some((tokio::time::Instant::now(), watch.channel.id.clone()));
            let generation = self.state.generation;
            let target = WatchTarget::of(&watch.channel);
            self.spawn_job(JobKind::FillerBeat, async move {
                let outcome = live::beat(api, target, None).await;
                JobResult::Beat { generation, channel_id: watch.channel.id, outcome }
            });
        }
        let actions = self.state.points.tick(&self.state.points_settings, now);
        self.run_points_actions(actions).await;
    }

    /// Runs what the points logic asked for: network actions become jobs, store actions
    /// store calls, timers bet timers, log actions log lines.
    ///
    /// A bet whose `Pending` row could not be stored is never sent: its `PlaceBet` is
    /// skipped and the points logic hears a refusal, so a crash can never lead to a second
    /// bet on the same event.
    pub(super) async fn run_points_actions(&mut self, actions: Vec<PointsAction>) {
        let mut unsaved: HashSet<String> = HashSet::new();
        for action in actions {
            match action {
                PointsAction::PlaceBet { bet } if unsaved.contains(&bet.event_id) => {}
                PointsAction::RecordPrediction(record) => {
                    let Err(error) = store_call(self.deps.store.insert_prediction(&record)).await else { continue };
                    self.log(LogLevel::Warning, format!("could not store channel points data: {error}"));
                    unsaved.insert(record.event_id.clone());
                    let now = self.now();
                    let follow_ups = self.state.points.on_bet_placed(&record.event_id, Err(error), now);
                    for follow_up in follow_ups {
                        self.run_points_action(follow_up).await;
                    }
                }
                other => self.run_points_action(other).await,
            }
        }
    }

    fn spawn_points(&mut self, job: impl Future<Output = PointsJobOutcome> + Send + 'static) {
        let generation = self.state.generation;
        self.spawn_job(JobKind::Points, async move { JobResult::Points { generation, outcome: job.await } });
    }

    async fn run_points_action(&mut self, action: PointsAction) {
        let api = self.state.session.as_ref().map(|s| s.api.clone());
        let store = self.deps.store.clone();
        let result = match action {
            PointsAction::Log { level, message } => {
                self.log(level, message);
                Ok(())
            }
            PointsAction::ScheduleBet { event_id, at } => {
                self.schedule_bet(event_id, at);
                Ok(())
            }
            PointsAction::CancelBet { event_id } => {
                if let Some(timer) = self.bet_timers.remove(&event_id) {
                    timer.abort();
                }
                Ok(())
            }
            PointsAction::RecordPrediction(record) => store_call(store.insert_prediction(&record)).await,
            PointsAction::DeletePrediction { event_id } => {
                store_call(store.delete_prediction(&event_id)).await.map(|_| ())
            }
            PointsAction::SettlePrediction { event_id, result, points_won, at, source } => {
                store_call(store.settle_prediction(&event_id, result, points_won, at, source)).await.map(|_| ())
            }
            PointsAction::ExpirePredictions { placed_before } => {
                match store_call(store.expire_predictions(placed_before)).await {
                    Ok(0) => Ok(()),
                    Ok(count) => {
                        self.log(LogLevel::Info, format!("{count} open bet(s) older than a day are now unknown"));
                        Ok(())
                    }
                    Err(error) => Err(error),
                }
            }
            PointsAction::RecordBalance(record) => store_call(store.record_balance(&record)).await,
            PointsAction::RecordPointsEvent(record) => store_call(store.record_points_event(&record)).await,
            network => {
                if let Some(api) = api {
                    self.spawn_points_network(api, network);
                }
                Ok(())
            }
        };
        if let Err(error) = result {
            self.log(LogLevel::Warning, format!("could not store channel points data: {error}"));
        }
    }

    fn spawn_points_network(&mut self, api: std::sync::Arc<dyn fall_model::TwitchApi>, action: PointsAction) {
        match action {
            PointsAction::ClaimChest { channel_id, claim_id } => {
                self.spawn_points(points_jobs::claim_chest(api, channel_id, claim_id));
            }
            PointsAction::PollChannel { channel_id, login } => {
                self.spawn_points(points_jobs::poll(api, channel_id, login))
            }
            PointsAction::FetchBetBalance { event_id, login } => {
                self.spawn_points(points_jobs::bet_balance(api, event_id, login));
            }
            PointsAction::PlaceBet { bet } => self.spawn_points(points_jobs::place_bet(api, bet)),
            _ => {}
        }
    }

    fn schedule_bet(&mut self, event_id: String, at: chrono::DateTime<chrono::Utc>) {
        if let Some(previous) = self.bet_timers.remove(&event_id) {
            previous.abort();
        }
        let delay = (at - self.now()).to_std().unwrap_or(Duration::ZERO);
        let generation = self.state.generation;
        let id = event_id.clone();
        let handle = self.spawn_job(JobKind::BetTimer, async move {
            tokio::time::sleep(delay).await;
            JobResult::BetDue { generation, event_id: id }
        });
        self.bet_timers.insert(event_id, handle);
    }

    async fn on_points_job(&mut self, outcome: PointsJobOutcome) {
        let now = self.now();
        let settings = self.state.points_settings.clone();
        let points = &mut self.state.points;
        let actions = match outcome {
            PointsJobOutcome::ChestClaimed { channel_id, outcome } => {
                points.on_chest_claimed(&channel_id, outcome.map_err(|e| e.to_string()), now)
            }
            PointsJobOutcome::Context { channel_id, outcome } => {
                points.on_context(&channel_id, outcome.map_err(|e| e.to_string()), &settings, now)
            }
            PointsJobOutcome::BetBalance { event_id, outcome } => points.on_bet_balance(
                &event_id,
                outcome.map_err(|e| e.to_string()),
                fall_points::actions::new_transaction_id(),
                &settings,
                now,
            ),
            PointsJobOutcome::BetPlaced { event_id, outcome } => points.on_bet_placed(&event_id, outcome, now),
        };
        self.run_points_actions(actions).await;
    }
}
