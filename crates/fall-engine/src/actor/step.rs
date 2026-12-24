//! Running the step plan and applying step job results.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use fall_model::dto::{HoldReason, MinerState, WatchMode};
use fall_model::pubsub::MAX_TRACKED_CHANNELS;
use fall_model::{Channel, FallError, LogLevel, Result, WatchBeat, WatchTarget};

use super::Actor;
use crate::channels::campaign_pick_order;
use crate::choose::{self, PickInput, manual_hold_reason};
use crate::consts::{
    HEARTBEAT_INTERVAL, NO_CAMPAIGN_SLEEP, NO_LIVE_CHANNEL_SLEEP, RECOVER_SLEEP, STEP_PAUSE, STRANDED_REMINDER_EVERY,
    STRANDED_WARNING_AFTER, UNWATCHABLE_WARNING_LIMIT,
};
use crate::jobs::idle::{self, IdleAnswer, IdlePurpose};
use crate::jobs::mine::{self, PassOutcome};
use crate::jobs::refresh::{self, RefreshInput, RefreshOutcome};
use crate::jobs::scan::keep_watched;
use crate::jobs::{JobResult, live, pick};
use crate::plan::{self, IDLE_NONE_ONLINE, StepPlan};
use crate::progress::{self, PassInput, PassVerdict};
use crate::state::Watch;
use crate::{ahead, claims, ranking, rules};

/// The sign-out reason when Twitch answers a call with a 401.
const TOKEN_REJECTED: &str = "Twitch rejected the token; sign in again";

/// How many people watch `channel`, for the log.
fn audience(channel: &Channel) -> String {
    if channel.online { format!("{} viewers", channel.viewers) } else { "offline".into() }
}

impl Actor {
    /// The step timer fired with no step job in flight: plan and run one step.
    pub(super) async fn on_wake(&mut self) {
        let now = self.now();
        self.drop_stale_drop_watch();
        self.drop_stray_points_watch();
        self.state.idle.behind_until.retain(|_, until| now < *until);
        let plan = plan::plan_step(&self.state, now);
        if plan.consumes_switch() {
            self.state.switch_requested = false;
        }
        match plan {
            StepPlan::Wait { state, detail, sleep } => {
                // Nothing can be mined, so the drop channel, its drop and a pick by hand are over.
                if state == MinerState::Idle {
                    self.state.manual_channel = None;
                    if self.state.watch.as_ref().is_some_and(|w| w.mode == WatchMode::Drops) {
                        self.state.watch = None;
                        self.state.drop_id = None;
                    }
                }
                self.set_state(state, detail);
                self.schedule(sleep + STEP_PAUSE);
            }
            StepPlan::Refresh => self.start_refresh(now),
            StepPlan::Mine => self.start_mine(),
            StepPlan::Switch { channel, campaign_id } => {
                self.switch_channel(channel, &campaign_id, now);
                self.start_mine();
            }
            StepPlan::PickAnyChannel => self.start_pick(now),
            StepPlan::AheadCheck => {
                let asked = ahead::to_check(&self.state, now);
                if self.state.points_settings.points_first {
                    // The same list, so the idle branch has nothing left to ask.
                    self.state.idle.last_walk = Some(now);
                }
                self.start_idle_check(IdlePurpose::Ahead { asked: asked.clone() }, asked);
            }
            StepPlan::IdleWalk => {
                self.state.idle.last_walk = Some(now);
                let logins = self.state.points_settings.idle_channels.clone();
                self.start_idle_check(IdlePurpose::Walk, logins);
            }
            StepPlan::IdleUpgradeCheck => {
                self.state.idle.last_upgrade_check = Some(now);
                let asked = ahead::to_look_up(&self.state, now);
                self.start_idle_check(IdlePurpose::Upgrade { asked: asked.clone() }, asked);
            }
            StepPlan::IdleBeat => self.start_idle_beat(now),
        }
    }

    /// A drop watch outlives its campaign when a refresh finds none left. Left in place, the
    /// idle walk that follows would read it as a manual drop pick and throw its answer away,
    /// and idle watching would start only after the next walk, minutes later.
    fn drop_stale_drop_watch(&mut self) {
        let is_drop_watch = self.state.watch.as_ref().is_some_and(|w| w.mode == WatchMode::Drops);
        let campaign_known =
            self.state.campaign_id.as_ref().is_some_and(|id| self.state.inventory.iter().any(|c| &c.id == id));
        if is_drop_watch && !campaign_known {
            self.state.watch = None;
            self.state.drop_id = None;
        }
    }

    /// A points channel that is neither on the list nor started by hand any more gets no more
    /// beats: the person removed it, or went back to drops.
    fn drop_stray_points_watch(&mut self) {
        let Some(watch) = self.state.watch.as_ref().filter(|w| w.mode == WatchMode::Points) else { return };
        let login = watch.channel.login.to_lowercase();
        let picked = self.state.idle.pick.as_ref().is_some_and(|pick| pick.login == login);
        if !picked && !self.state.points_settings.idle_channels.contains(&login) {
            self.state.watch = None;
        }
    }

    fn api(&self) -> Option<Arc<dyn fall_model::TwitchApi>> {
        self.state.session.as_ref().map(|s| s.api.clone())
    }

    fn start_refresh(&mut self, now: DateTime<Utc>) {
        let Some(api) = self.api() else { return self.schedule(STEP_PAUSE) };
        self.set_state(MinerState::Fetching, "fetching campaigns");
        self.refresh_requested = false;
        // Released before the job reads the ledger, so this refresh may claim those drops.
        self.state.unknown_claims.clear();
        let input = RefreshInput {
            api,
            log: self.deps.log.clone(),
            ledger: Arc::clone(&self.state.claims),
            settings: self.state.settings.clone(),
            watched: self.state.watch.as_ref().map(|w| w.channel.clone()),
            mining: self.state.campaign_id.clone(),
            now,
        };
        let generation = self.state.generation;
        self.spawn_step(async move { JobResult::Refreshed { generation, outcome: refresh::run(input).await } });
    }

    fn start_mine(&mut self) {
        let (Some(api), Some(watch)) = (self.api(), self.state.watch.clone()) else {
            return self.schedule(STEP_PAUSE);
        };
        let channel = watch.channel;
        self.set_state(MinerState::Watching, format!("watching {}", channel.display_name));
        if let Some(wait) = self.filler_wait(&channel.id) {
            return self.schedule(wait);
        }
        self.state.beat_in_flight = true;
        self.beat_started = tokio::time::Instant::now();
        let (log, generation) = (self.deps.log.clone(), self.state.generation);
        let target = WatchTarget::of(&channel);
        self.spawn_step(async move {
            JobResult::Mined { generation, outcome: mine::run(api, log, target, channel.display_name).await }
        });
    }

    /// How long a beat on `channel_id` still waits because a gap filler beat started on it
    /// less than `HEARTBEAT_INTERVAL` ago, which happens when a refresh outlasts the gap.
    fn filler_wait(&self, channel_id: &str) -> Option<Duration> {
        let (started, channel) = self.filler_started.as_ref()?;
        let wait = HEARTBEAT_INTERVAL.saturating_sub(started.elapsed());
        (channel == channel_id && !wait.is_zero()).then_some(wait)
    }

    /// Schedules the next beat `HEARTBEAT_INTERVAL` after the start of the last one.
    fn schedule_next_beat(&mut self) {
        let until_next = HEARTBEAT_INTERVAL.saturating_sub(self.beat_started.elapsed());
        self.schedule(until_next);
    }

    fn start_pick(&mut self, now: DateTime<Utc>) {
        let Some(api) = self.api() else { return self.schedule(STEP_PAUSE) };
        self.state.idle.last_drop_check = Some(now);
        let order = campaign_pick_order(
            &self.state.inventory,
            &self.state.ranked,
            self.state.campaign_id.as_deref(),
            self.state.manual_campaign.as_deref(),
            &self.state.settings,
        );
        let campaigns: Vec<_> = order
            .iter()
            .filter_map(|id| self.state.inventory.iter().find(|c| &c.id == id))
            .filter(|c| rules::earnable_drop(c, now).is_some())
            .cloned()
            .collect();
        let (log, silent) = (self.deps.log.clone(), self.state.silent_until.clone());
        let generation = self.state.generation;
        self.spawn_step(async move {
            JobResult::Picked { generation, outcome: pick::run(api, log, campaigns, silent, now).await }
        });
    }

    fn start_idle_check(&mut self, purpose: IdlePurpose, logins: Vec<String>) {
        let Some(api) = self.api() else { return self.schedule(STEP_PAUSE) };
        let generation = self.state.generation;
        self.spawn_step(async move {
            JobResult::IdleChecked { generation, purpose, outcome: idle::check(api, logins).await }
        });
    }

    fn start_idle_beat(&mut self, now: DateTime<Utc>) {
        let (Some(api), Some(watch)) = (self.api(), self.state.watch.clone()) else {
            return self.schedule(STEP_PAUSE);
        };
        self.set_state(MinerState::Watching, format!("watching {} for channel points", watch.channel.display_name));
        if let Some(wait) = self.filler_wait(&watch.channel.id) {
            return self.schedule(wait);
        }
        // Set before the beat, like the gap filler, so a failing idle channel is not beaten
        // twice in a row.
        self.state.last_heartbeat = now;
        self.state.beat_in_flight = true;
        self.beat_started = tokio::time::Instant::now();
        let generation = self.state.generation;
        let channel_id = watch.channel.id.clone();
        let target = WatchTarget::of(&watch.channel);
        self.spawn_step(async move {
            JobResult::Beat { generation, channel_id, outcome: live::beat(api, target, None).await }
        });
    }

    /// Records the channel to watch for a campaign.
    fn switch_channel(&mut self, channel: Channel, campaign_id: &str, now: DateTime<Utc>) {
        let Some(campaign) = self.state.inventory.iter().find(|c| c.id == campaign_id).cloned() else { return };
        if self.state.manual_campaign.as_deref().is_some_and(|manual| manual != campaign_id) {
            self.state.manual_campaign = None;
        }
        if self.state.manual_channel.as_deref().is_some_and(|picked| picked != channel.id) {
            self.state.manual_channel = None;
        }
        let left = self.state.watch.clone();
        self.state.streak.switch_to(&channel.id, now);
        let changed = self.state.campaign_id.as_deref() != Some(campaign_id);
        if changed {
            self.state.hold = if self.state.manual_campaign.as_deref() == Some(campaign_id) {
                manual_hold_reason(&self.state.ranked, campaign_id)
            } else if self.state.ranked.first().is_some_and(|first| first != campaign_id) {
                HoldReason::NoChannel
            } else {
                HoldReason::None
            };
        }
        // The same channel again (another campaign on it) has been watched all along.
        let since = left.as_ref().filter(|w| w.channel.id == channel.id).map_or(now, |w| w.since);
        if let Some(Watch { channel: left, .. }) = left.filter(|w| w.channel.id != channel.id) {
            self.log(
                LogLevel::Info,
                format!(
                    "channel switch: leaving {} ({}, {}) for {} ({}, {}) to work on {}",
                    left.display_name,
                    left.game.name,
                    audience(&left),
                    channel.display_name,
                    campaign.game.name,
                    audience(&channel),
                    campaign.name
                ),
            );
        }
        self.log(
            LogLevel::Info,
            format!("watching {} ({}) for {}", channel.display_name, campaign.game.name, campaign.name),
        );
        self.state.campaign_id = Some(campaign.id.clone());
        self.state.drop_id = rules::earnable_drop(&campaign, now).map(|d| d.id.clone());
        self.track_watched(&channel);
        self.state.watch = Some(Watch { channel, mode: WatchMode::Drops, since });
    }

    /// Keeps the watched channel in the tracked set, evicting the quietest other channel
    /// when the set is full.
    fn track_watched(&mut self, channel: &Channel) {
        let tracked = &mut self.state.tracked;
        if !tracked.contains_key(&channel.id) && tracked.len() >= MAX_TRACKED_CHANNELS {
            let quietest = tracked.values().min_by_key(|c| (c.online, c.viewers)).map(|c| c.id.clone());
            if let Some(id) = quietest {
                tracked.remove(&id);
            }
        }
        tracked.insert(channel.id.clone(), channel.clone());
    }

    /// `fail`: a 401 signs out without backoff; anything else backs off.
    async fn fail(&mut self, error: FallError) {
        if error == FallError::Unauthorized {
            self.sign_out_rejected().await;
            return;
        }
        self.state.last_error = error.to_string();
        let detail = self.state.last_error.clone();
        self.set_state(MinerState::Error, detail);
        self.state.failures = self.state.failures.saturating_add(1);
        self.schedule(plan::failure_backoff(self.state.failures) + STEP_PAUSE);
    }

    /// Twitch refused the token in a step or a side job: sign out without backoff.
    pub(super) async fn sign_out_rejected(&mut self) {
        self.reject_token(TOKEN_REJECTED).await;
        self.schedule(STEP_PAUSE);
    }

    pub(super) async fn on_step_done(&mut self, result: JobResult) {
        self.step_in_flight = false;
        if matches!(result, JobResult::Mined { .. }) && result.rejects_token() {
            self.state.beat_in_flight = false;
            return self.sign_out_rejected().await;
        }
        match result {
            JobResult::Refreshed { outcome, .. } => match outcome {
                Ok(outcome) => {
                    self.apply_refresh(outcome).await;
                    self.state.failures = 0;
                    self.schedule(STEP_PAUSE);
                }
                Err(error) => self.fail(error).await,
            },
            JobResult::Mined { outcome, .. } => self.on_mined(outcome).await,
            JobResult::Picked { outcome, .. } => self.on_picked(outcome).await,
            JobResult::IdleChecked { purpose: IdlePurpose::Ahead { asked }, outcome, .. } => match outcome {
                Err(FallError::Unauthorized) => self.fail(FallError::Unauthorized).await,
                outcome => self.on_ahead_answer(&asked, outcome),
            },
            JobResult::IdleChecked { purpose, outcome, .. } => match outcome {
                Ok(answer) => self.on_idle_answer(purpose, answer),
                Err(error) => self.fail(error).await,
            },
            JobResult::Beat { channel_id, outcome, .. } => self.on_idle_beat(&channel_id, outcome),
            _ => self.schedule(STEP_PAUSE),
        }
    }

    async fn on_mined(&mut self, outcome: PassOutcome) {
        self.state.beat_in_flight = false;
        self.report_segment_hosts();
        let now = self.now();
        let mined = |w: &Watch| w.mode == WatchMode::Drops && w.channel.id == outcome.channel_id;
        let Some(watch) = self.state.watch.clone().filter(mined) else {
            // The channel changed while the pass ran (a manual switch): the next step decides.
            return self.schedule(STEP_PAUSE);
        };
        if outcome.beat.is_ok() {
            self.state.last_heartbeat = now;
            self.count_watch_time(&outcome.channel_id);
        }
        if let Some(answer) = &outcome.current {
            self.note_current_answer(&watch.channel.display_name, answer);
        }
        let current = match outcome.current {
            Some(Err(error)) => {
                self.log(LogLevel::Warning, format!("progress query failed: {error}"));
                None
            }
            Some(Ok(current)) => current,
            None => None,
        };
        if let Some(line) = current.as_ref().and_then(|c| progress::progress_log(&self.state.inventory, c)) {
            self.log(LogLevel::Call, line);
        }
        let beat_error = outcome.beat.err().map(|e| e.to_string());
        let drop_id = self.state.drop_id.clone().unwrap_or_default();
        let input = PassInput {
            drop_id: &drop_id,
            channel_id: &watch.channel.id,
            channel_name: &watch.channel.display_name,
            beat_error: beat_error.as_deref(),
            current: current.as_ref(),
            now,
        };
        let verdict = progress::judge_pass(
            Arc::make_mut(&mut self.state.inventory).as_mut_slice(),
            &mut self.state.streak,
            input,
        );
        self.state.failures = 0;
        match verdict {
            PassVerdict::Continue => self.schedule_next_beat(),
            PassVerdict::Hold { message } => {
                self.log(LogLevel::Warning, message);
                self.schedule_next_beat();
            }
            PassVerdict::BeatFailed { message } | PassVerdict::GiveUpDrop { message } => {
                self.log(LogLevel::Warning, message);
                self.recover();
            }
            PassVerdict::LeaveChannel { channel_id, message } => {
                self.log(LogLevel::Info, message);
                progress::note_silent_leave(&mut self.state.silent_until, &channel_id, now);
                self.state.went_silent.insert(channel_id);
                self.recover();
            }
        }
    }

    /// Logs what `DropCurrentSessionContext` answered when it differs from the last answer,
    /// so a live log shows which progress sources work without a line per beat.
    fn note_current_answer(&mut self, channel_name: &str, answer: &Result<Option<fall_model::CurrentDrop>>) {
        let line = format!("current drop answer for {channel_name}: {}", progress::answer_summary(answer));
        if self.last_current_answer.as_deref() != Some(line.as_str()) {
            self.log(LogLevel::Call, line.clone());
            self.last_current_answer = Some(line);
        }
    }

    /// Clears the channel and drop, then waits `RECOVER_SLEEP`.
    fn recover(&mut self) {
        self.filler_started = None;
        self.state.watch = None;
        self.state.drop_id = None;
        self.schedule(RECOVER_SLEEP + STEP_PAUSE);
    }

    async fn on_picked(&mut self, outcome: Result<Option<(Channel, String)>>) {
        match outcome {
            // A person started a stream while the search ran.
            Ok(Some(_)) if ahead::holds(&self.state, self.now()) => {
                self.state.failures = 0;
                self.schedule(STEP_PAUSE);
            }
            Ok(Some((channel, campaign_id))) => {
                self.state.failures = 0;
                let now = self.now();
                self.switch_channel(channel, &campaign_id, now);
                self.start_mine();
            }
            Ok(None) => {
                self.state.failures = 0;
                self.state.manual_channel = None;
                if self.state.watch.as_ref().is_some_and(|w| w.mode == WatchMode::Drops) {
                    self.state.watch = None;
                }
                self.state.drop_id = None;
                if self.state.points_settings.idle_channels.is_empty() {
                    self.set_state(MinerState::Idle, "no live channel found");
                    self.schedule(NO_LIVE_CHANNEL_SLEEP + STEP_PAUSE);
                } else {
                    // The idle list keeps the account earning points until the next search.
                    self.schedule(STEP_PAUSE);
                }
            }
            Err(error) => self.fail(error).await,
        }
    }

    /// Records what an idle check saw for every login it asked about.
    pub(super) fn note_idle_online(&mut self, logins: &[String], answer: &IdleAnswer) {
        for login in logins {
            let online = answer.get(&login.to_lowercase()).is_some_and(|c| c.online);
            self.state.idle.online.insert(login.to_lowercase(), online);
        }
    }

    /// Which of the channels that come before drops are live. A failed check costs the drop
    /// nothing: it goes on until the next one.
    fn on_ahead_answer(&mut self, asked: &[String], outcome: Result<IdleAnswer>) {
        let now = self.now();
        // A change of the channels while the check ran makes the next step ask again.
        if asked == ahead::to_check(&self.state, now) {
            self.state.idle.last_ahead_check = Some(now);
        }
        match outcome {
            Err(error) => {
                self.log(LogLevel::Warning, format!("could not check which of your channels are live: {error}"));
            }
            Ok(answer) => {
                self.note_points_answer(asked, &answer);
                let list = ahead::candidates(&self.state, now);
                if !ahead::holds(&self.state, now)
                    && let Some(channel) = fall_points::idle::first_online(&list, &answer)
                {
                    // The miner leaves the drop channel a person picked, so that pick is over.
                    self.state.manual_channel = None;
                    self.watch_idle(channel);
                }
            }
        }
        self.schedule(STEP_PAUSE);
    }

    /// Records what a check saw of the `asked` logins.
    fn note_points_answer(&mut self, asked: &[String], answer: &IdleAnswer) {
        self.note_idle_online(asked, answer);
        let now = self.now();
        if let Some(line) = ahead::note_answer(&mut self.state, asked, answer, now) {
            self.log(LogLevel::Info, line);
        }
    }

    fn on_idle_answer(&mut self, purpose: IdlePurpose, answer: IdleAnswer) {
        self.state.failures = 0;
        let list = self.state.points_settings.idle_channels.clone();
        match purpose {
            // A manual drop watch that started during the check wins over its answer.
            _ if self.state.watch.as_ref().is_some_and(|w| w.mode == WatchMode::Drops) => {
                self.schedule(STEP_PAUSE);
            }
            IdlePurpose::Upgrade { asked } => {
                self.note_points_answer(&asked, &answer);
                let above = ahead::above(&self.state, self.now());
                if let Some(channel) = fall_points::idle::first_online(&above, &answer) {
                    self.log(
                        LogLevel::Info,
                        format!("{} is live and ranks higher on your list, moving there", channel.display_name),
                    );
                    self.watch_idle(channel);
                }
                self.schedule(STEP_PAUSE);
            }
            // A person started a stream while the walk ran.
            _ if ahead::holds(&self.state, self.now()) => self.schedule(STEP_PAUSE),
            _ => {
                self.note_idle_online(&list, &answer);
                match fall_points::idle::first_online(&list, &answer) {
                    Some(channel) => {
                        self.idle_none_logged = false;
                        self.watch_idle(channel);
                    }
                    None => {
                        if self.state.watch.as_ref().is_some_and(|w| w.mode == WatchMode::Drops) {
                            self.state.watch = None;
                            self.state.drop_id = None;
                        }
                        let level = if self.idle_none_logged { LogLevel::Call } else { LogLevel::Info };
                        self.idle_none_logged = true;
                        self.log(level, IDLE_NONE_ONLINE);
                        self.set_state(MinerState::Idle, IDLE_NONE_ONLINE);
                        return self.schedule(NO_CAMPAIGN_SLEEP + STEP_PAUSE);
                    }
                }
                self.schedule(STEP_PAUSE);
            }
        }
    }

    /// Watches a channel for channel points.
    pub(super) fn watch_idle(&mut self, channel: Channel) {
        let detail = format!("watching {} for channel points", channel.display_name);
        self.log(LogLevel::Info, detail.clone());
        self.set_state(MinerState::Watching, detail);
        self.state.idle.manual_pick = false;
        self.state.drop_id = None;
        self.state.idle.failing_since = None;
        self.track_watched(&channel);
        let since = self.now();
        self.state.watch = Some(Watch { channel, mode: WatchMode::Points, since });
    }

    fn on_idle_beat(&mut self, channel_id: &str, outcome: Result<WatchBeat>) {
        self.state.beat_in_flight = false;
        self.report_segment_hosts();
        let name = self.state.watch.as_ref().map(|w| w.channel.display_name.clone()).unwrap_or_default();
        match outcome {
            Ok(beat) => {
                self.state.idle.failing_since = None;
                self.count_watch_time(channel_id);
                live::log_beat(&self.deps.log, &name, &beat);
            }
            Err(error) => {
                self.log(LogLevel::Warning, format!("watch heartbeat failed for {name}: {error}"));
                self.note_idle_failure(&error);
            }
        }
        self.schedule_next_beat();
    }

    /// The part of a refresh the actor owns: grants, ranking, the tracked set, the pick and the
    /// logs.
    async fn apply_refresh(&mut self, outcome: RefreshOutcome) {
        let now = self.now();
        let RefreshOutcome { inventory, claimed, tracked, scan } = outcome;
        // A websocket claim for an unknown drop that landed while this refresh ran must not
        // mark the drop claimed below; the next refresh claims it.
        self.state.unknown_claims.clear();
        let mut campaigns = inventory.campaigns;
        let images = &inventory.reward_images;
        let granted =
            claims::granted_since(&mut self.state.claim_baseline, &campaigns, images, &self.state.claims, now);
        for record in &granted {
            self.log(LogLevel::Info, format!("drop granted: {} ({})", record.drop_name, record.game));
        }
        for record in claimed.iter().chain(&granted) {
            self.store_claim(record).await;
        }
        campaigns.iter_mut().flat_map(|c| c.drops.iter_mut()).for_each(|d| d.overrun_beats = 0);
        claims::reconcile(&mut campaigns, &self.state.claims.snapshot());
        let ranked = ranking::ranked_campaigns(&campaigns, &self.state.settings, now);
        let scanned = ranking::campaigns_within(&campaigns, &ranked, now);

        let mut fresh = tracked;
        if let Some(watch) = self.state.watch.as_mut() {
            scan.count_again(&mut watch.channel);
            keep_watched(&mut fresh, &watch.channel);
        }
        self.state.tracked = fresh.iter().map(|c| (c.id.clone(), c.clone())).collect();
        self.state.pending_online.clear();
        self.log(LogLevel::Call, format!("tracking {} channel(s) for drop progress", self.state.tracked.len()));
        self.warn_stranded(&campaigns, &scanned, &scan.stranded);

        let previous = self.state.campaign_id.clone();
        let manual = self.state.manual_campaign.clone();
        let mut pick = choose::pick_campaign(PickInput {
            campaigns: &campaigns,
            ranked: &ranked,
            settings: &self.state.settings,
            current: previous.as_deref(),
            manual: manual.as_deref(),
            tracked: &fresh,
            now,
        });
        if let Some(manual_id) = &manual {
            if choose::manual_selection_locked(&campaigns, &ranked, manual_id, now) {
                let campaign = campaigns.iter().find(|c| &c.id == manual_id);
                pick.campaign_id = Some(manual_id.clone());
                pick.drop_id = campaign.and_then(|c| rules::earnable_drop(c, now)).map(|d| d.id.clone());
                pick.hold = manual_hold_reason(&ranked, manual_id);
            } else {
                self.state.manual_campaign = None;
            }
        }
        self.warn_unfinishable(&campaigns, previous.as_deref(), manual.as_deref(), now);
        let selected = pick.campaign_id.as_ref().and_then(|id| campaigns.iter().find(|c| &c.id == id));
        let (detail, line) = match selected {
            Some(c) => (
                format!("working on {}", c.game.name),
                format!(
                    "campaign selected: {} ({}), {} minute(s) remaining",
                    c.name,
                    c.game.name,
                    rules::campaign_remaining(c)
                ),
            ),
            None => ("no campaign available".to_owned(), "no campaign can be progressed right now".to_owned()),
        };
        self.note_inventory_progress(previous.as_deref(), &campaigns, now);
        self.state.inventory = Arc::new(campaigns);
        self.state.inventory_updated_at = now;
        self.state.ranked = Arc::new(ranked);
        self.state.reward_images = Arc::new(inventory.reward_images);
        self.state.campaign_id = pick.campaign_id;
        self.state.drop_id = pick.drop_id;
        self.state.hold = pick.hold;
        // A refresh asked for while this one ran still happens on the next step.
        self.state.last_refresh = if self.refresh_requested { fall_model::time::zero_time() } else { now };
        self.state.last_error.clear();
        if self.state.watch.as_ref().is_none_or(|w| w.mode != WatchMode::Points) {
            self.state.detail = detail;
        }
        self.log(LogLevel::Info, line);
    }

    /// A refresh that shows more watched minutes on the mined campaign than the engine knew is
    /// progress for the watched channel, like a GQL session or a websocket `drop-progress`.
    /// The refresh already zeroed every drop's overrun.
    fn note_inventory_progress(&mut self, mined: Option<&str>, campaigns: &[fall_model::Campaign], now: DateTime<Utc>) {
        let Some(watch) = self.state.watch.as_ref().filter(|w| w.mode == WatchMode::Drops) else { return };
        let Some(line) = mined.and_then(|id| progress::inventory_progress(&self.state.inventory, campaigns, id)) else {
            return;
        };
        self.state.streak.restart(&watch.channel.id, now);
        self.log(LogLevel::Info, line);
    }

    /// Warns about campaigns without a channel: at the second scan in a row and then every half
    /// hour. Three are named, the others counted.
    fn warn_stranded(
        &mut self,
        campaigns: &[fall_model::Campaign],
        scanned: &[String],
        stranded: &std::collections::HashMap<String, String>,
    ) {
        let mut counts = std::collections::HashMap::new();
        let mut lines = Vec::new();
        let mut unnamed = 0;
        for id in scanned {
            let Some(reason) = stranded.get(id) else { continue };
            let count = self.state.unwatchable.get(id).copied().unwrap_or(0) + 1;
            counts.insert(id.clone(), count);
            let due = count == STRANDED_WARNING_AFTER || count % STRANDED_REMINDER_EVERY == 0;
            if !due {
                continue;
            }
            if lines.len() == UNWATCHABLE_WARNING_LIMIT {
                unnamed += 1;
                continue;
            }
            if let Some(campaign) = campaigns.iter().find(|c| &c.id == id) {
                lines.push(format!(
                    "no channel to watch {} ({}); {count} scan(s) in a row, {reason}; the drop cannot progress",
                    campaign.name, campaign.game.name
                ));
            }
        }
        if unnamed > 0 {
            lines.push(format!("no channel to watch {unnamed} more campaign(s) either"));
        }
        self.state.unwatchable = counts;
        for line in lines {
            self.log(LogLevel::Warning, line);
        }
    }

    /// Warns about campaigns that cannot finish: once per campaign until it can finish again.
    fn warn_unfinishable(
        &mut self,
        campaigns: &[fall_model::Campaign],
        previous: Option<&str>,
        manual: Option<&str>,
        now: DateTime<Utc>,
    ) {
        let mut warned: HashSet<String> = campaigns
            .iter()
            .filter(|c| self.state.unfinishable_warned.contains(&c.id) && !rules::campaign_finishable(c, now))
            .map(|c| c.id.clone())
            .collect();
        for (id, is_manual) in [(previous, false), (manual, true)] {
            let Some(id) = id.filter(|id| !warned.contains(*id)) else { continue };
            let Some(campaign) = campaigns.iter().find(|c| c.id == id) else { continue };
            if let Some(line) = choose::unfinishable_warning(campaign, is_manual, now) {
                warned.insert(id.to_owned());
                self.log(LogLevel::Warning, line);
            }
        }
        self.state.unfinishable_warned = warned;
    }
}
