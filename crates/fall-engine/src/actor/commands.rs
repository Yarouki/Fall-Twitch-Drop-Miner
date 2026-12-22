//! Command handlers.

use std::sync::Arc;
use std::time::Duration;

use fall_model::channel::normalize_login;
use fall_model::dto::{MinerState, WatchMode};
use fall_model::{
    AccessToken, FallError, LogLevel, PointsSettings, PointsSettingsPatch, PriorityMode, Result, Settings,
    SettingsPatch,
};
use tokio::task::AbortHandle;

use super::{Actor, JobKind, store_call};
use crate::channels::channel_earns;
use crate::choose::manual_hold_reason;
use crate::command::{Command, Reply, SessionClient};
use crate::jobs::idle::{self, IdlePurpose};
use crate::jobs::{ConnectPurpose, JobResult, session};
use crate::plan::CONNECTING_DETAIL;
use crate::state::Watch;
use crate::{ahead, ranking, rules, settings};

fn mode_name(mode: PriorityMode) -> &'static str {
    match mode {
        PriorityMode::EndingSoonest => "ending_soonest",
        PriorityMode::LowAvailability => "low_availability",
    }
}

impl Actor {
    pub(super) async fn on_command(&mut self, command: Command) {
        match command {
            Command::Start(reply) => {
                let result = self.start();
                let _ = reply.send(result);
            }
            Command::Stop(reply) => {
                let result = self.stop().await;
                let _ = reply.send(result);
            }
            Command::Reload(reply) => self.reload(reply).await,
            Command::WatchChannel { id, reply } => {
                let result = self.watch_channel(&id);
                let _ = reply.send(result);
            }
            Command::UpdateSettings { patch, reply } => {
                let result = self.update_settings(patch).await;
                let _ = reply.send(result);
            }
            Command::UpdatePointsSettings { patch, reply } => {
                let result = self.update_points_settings(patch).await;
                let _ = reply.send(result);
            }
            Command::SignIn { token, reply } => self.sign_in(token, reply).await,
            Command::SignOut(reply) => self.sign_out(reply).await,
            Command::NextIdleChannel(reply) => self.next_idle_channel(reply),
            Command::WatchForPoints { login, reply } => self.watch_for_points(&login, reply),
            Command::BackToDrops(reply) => {
                self.log(LogLevel::Info, "back to drops");
                self.cancel_points_move();
                ahead::leave_for_drops(&mut self.state);
                self.kick();
                let _ = reply.send(Ok(()));
            }
            Command::Client(reply) => {
                let client = self.state.session.as_ref().map(|session| SessionClient(session.api.clone()));
                let _ = reply.send(client.ok_or(FallError::NotSignedIn));
            }
            // The loop handles shutdown before it reaches here.
            Command::Shutdown(done) => {
                let _ = done.send(());
            }
        }
    }

    /// `Start`: clears the stop of this run, opens the live connection, steps.
    pub(super) fn start(&mut self) -> Result<()> {
        self.state.stopped = false;
        if self.state.session.is_some() {
            self.set_state(MinerState::Idle, "starting");
        } else if self.state.connecting {
            self.set_state(MinerState::Fetching, CONNECTING_DETAIL);
        } else if self.state.reconnecting {
            let detail = self.state.last_error.clone();
            self.set_state(MinerState::Error, detail);
        } else {
            self.set_state(MinerState::LoggedOut, "waiting for a sign-in");
        }
        self.log(LogLevel::Info, "mining started");
        // What the last checks saw is as old as the pause.
        self.state.idle.last_ahead_check = None;
        self.state.idle.last_walk = None;
        self.open_pubsub();
        self.kick();
        Ok(())
    }

    /// `Stop`: ends in-flight work, closes the live connection and stops watching until Start
    /// or until Fall closes. The stop is not stored, so the next launch mines. The inventory
    /// stays visible.
    async fn stop(&mut self) -> Result<()> {
        self.state.stopped = true;
        self.state.generation += 1;
        self.abort_generation();
        self.store_watch_time().await;
        self.state.clear_claims();
        self.state.watch = None;
        self.state.drop_id = None;
        self.set_state(MinerState::Stopped, "stopped");
        self.close_pubsub().await;
        self.log(LogLevel::Info, "mining stopped");
        self.kick();
        Ok(())
    }

    /// `WatchChannel`: a manual pick of a tracked channel by ID, login or display name.
    fn watch_channel(&mut self, id: &str) -> Result<()> {
        let lookup = id.trim();
        if lookup.is_empty() {
            return Err(FallError::ChannelUnknown);
        }
        let channel = self
            .state
            .tracked
            .get(lookup)
            .or_else(|| {
                self.state
                    .tracked
                    .values()
                    .find(|c| c.login.eq_ignore_ascii_case(lookup) || c.display_name.eq_ignore_ascii_case(lookup))
            })
            .cloned()
            .ok_or(FallError::ChannelUnknown)?;
        if !channel.online {
            return Err(FallError::ChannelOffline);
        }
        let now = self.now();
        let picked = self.state.ranked.iter().find_map(|campaign_id| {
            let campaign = self.state.inventory.iter().find(|c| &c.id == campaign_id)?;
            if !channel_earns(&channel, campaign, now) {
                return None;
            }
            let drop = rules::earnable_drop(campaign, now)?;
            Some((campaign.id.clone(), campaign.name.clone(), campaign.game.name.clone(), drop.id.clone()))
        });
        let (campaign_id, campaign_name, game, drop_id) = picked.ok_or(FallError::ChannelNoCampaign)?;
        self.log(LogLevel::Info, format!("manual switch to {} ({game}) for {campaign_name}", channel.display_name));
        self.state.streak.restart(&channel.id, now);
        self.cancel_points_move();
        ahead::leave_for_drops(&mut self.state);
        self.state.manual_channel = Some(channel.id.clone());
        self.state.watch = Some(Watch { channel, mode: WatchMode::Drops, since: now });
        self.state.hold = manual_hold_reason(&self.state.ranked, &campaign_id);
        self.state.manual_campaign = Some(campaign_id.clone());
        self.state.campaign_id = Some(campaign_id);
        self.state.drop_id = Some(drop_id);
        self.state.switch_requested = false;
        self.kick();
        Ok(())
    }

    /// `UpdateSettings`: validate, store, clear the manual pick, refresh next.
    async fn update_settings(&mut self, patch: SettingsPatch) -> Result<Settings> {
        let next = settings::apply_patch(&self.state.settings, patch)?;
        store_call(self.deps.store.save_settings(&next)).await?;
        self.log(
            LogLevel::Info,
            format!(
                "settings updated: mode={} priority={} exclude={}",
                mode_name(next.priority_mode),
                next.priority.join(","),
                next.exclude.join(",")
            ),
        );
        self.state.settings = next.clone();
        // The refresh picks by the new order; the status shows it already.
        self.state.ranked = Arc::new(ranking::ranked_campaigns(&self.state.inventory, &next, self.now()));
        self.state.manual_campaign = None;
        self.state.hold = fall_model::dto::HoldReason::None;
        self.request_refresh();
        self.kick();
        Ok(next)
    }

    /// Connects the stored token when nothing is connected and Twitch has not refused it.
    pub(super) async fn reconnect_stored(&mut self) {
        if self.state.session.is_some() || !self.state.token_stored || self.state.token_rejected {
            return;
        }
        match store_call(self.deps.store.load_token()).await {
            Ok(Some(stored)) => self.connect_stored(stored.token).await,
            Ok(None) => {}
            Err(error) => self.log(LogLevel::Warning, format!("could not read the token: {error}")),
        }
    }

    /// `UpdatePointsSettings`: store, tell the points logic, push topics at once, and look at the
    /// channels again when their list, their marks or their place before drops changed.
    async fn update_points_settings(&mut self, patch: PointsSettingsPatch) -> Result<PointsSettings> {
        let next = settings::apply_points_patch(&self.state.points_settings, patch)?;
        store_call(self.deps.store.save_points_settings(&next)).await?;
        let previous = std::mem::replace(&mut self.state.points_settings, next.clone());
        let choice = |s: &PointsSettings| {
            (s.idle_channels.clone(), s.before_drops.clone(), s.points_first, s.drops_while_offline)
        };
        let choice_changed = choice(&next) != choice(&previous);
        if next.points_first != previous.points_first {
            self.log(LogLevel::Info, if next.points_first { "points come first" } else { "drops come first" });
            if next.points_first {
                ahead::put_points_first(&mut self.state);
            } else {
                self.cancel_points_move();
                ahead::leave_for_drops(&mut self.state);
            }
        }
        // A new mark counts for the stream that runs now.
        self.state.idle.left.retain(|login| previous.before_drops.contains(login));
        let actions = self.state.points.on_settings_changed(&next, self.now());
        self.run_points_actions(actions).await;
        self.sync_topics();
        if next.idle_channels != previous.idle_channels {
            // A new order counts from its top.
            self.state.idle.manual_pick = false;
        }
        if choice_changed {
            self.state.idle.last_ahead_check = None;
            self.state.idle.last_walk = None;
            self.state.idle.last_upgrade_check = None;
            self.idle_none_logged = false;
        }
        self.kick();
        Ok(next)
    }

    async fn sign_in(&mut self, token: AccessToken, reply: Reply<fall_model::Identity>) {
        // The boot connect or a retry still connecting the old stored token would otherwise
        // install its session first and turn this sign-in's answer into `Cancelled`.
        self.cancel_boot_retry();
        self.spawn_connect(token, ConnectPurpose::SignIn(reply)).await;
    }

    /// `Reload`: re-read the stored token and connect again.
    async fn reload(&mut self, reply: Reply<()>) {
        let token = match store_call(self.deps.store.load_token()).await {
            Ok(Some(stored)) => stored.token,
            Ok(None) => {
                self.log(LogLevel::Warning, format!("reload failed: {}", FallError::NotSignedIn));
                let _ = reply.send(Err(FallError::NotSignedIn));
                return;
            }
            Err(error) => {
                self.log(LogLevel::Warning, format!("reload failed: {error}"));
                let _ = reply.send(Err(error));
                return;
            }
        };
        self.spawn_connect(token, ConnectPurpose::Reload(reply)).await;
    }

    pub(super) async fn spawn_connect(&mut self, token: AccessToken, purpose: ConnectPurpose) -> AbortHandle {
        self.spawn_connect_after(Duration::ZERO, token, purpose).await
    }

    /// Connects after `delay`.
    pub(super) async fn spawn_connect_after(
        &mut self,
        delay: Duration,
        token: AccessToken,
        purpose: ConnectPurpose,
    ) -> AbortHandle {
        let config = self.client_config().await;
        let connector = self.deps.connector.clone();
        let epoch = self.session_epoch;
        let job_token = token.clone();
        self.spawn_job(JobKind::Session, async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let outcome = session::connect(connector, job_token, config).await;
            JobResult::Connected { generation: epoch, purpose, token, outcome }
        })
    }

    /// `SignOut`: revoke (live client, or the connector when the session is gone), then the
    /// result handler deletes the row and signs out.
    async fn sign_out(&mut self, reply: Reply<fall_model::dto::SignOutResult>) {
        let api = self.state.session.as_ref().map(|s| s.api.clone());
        let token = match &self.state.session {
            Some(session) => Some(session.token.clone()),
            None => match store_call(self.deps.store.load_token()).await {
                Ok(stored) => stored.map(|stored| stored.token),
                Err(error) => {
                    self.log(LogLevel::Warning, format!("could not read the token to revoke it: {error}"));
                    None
                }
            },
        };
        let Some(token) = token else {
            self.on_signed_out(reply, Ok(())).await;
            return;
        };
        let config = self.client_config().await;
        let connector = self.deps.connector.clone();
        self.spawn_job(JobKind::Session, async move {
            let outcome = session::revoke(api, connector, token, config).await;
            JobResult::SignedOut { reply, outcome }
        });
    }

    /// `WatchForPoints`: one stream call says whether the channel is live.
    fn watch_for_points(&mut self, login: &str, reply: Reply<()>) {
        let Some(login) = normalize_login(login) else {
            let _ = reply.send(Err(FallError::ChannelUnknown));
            return;
        };
        self.start_points_move(IdlePurpose::ByHand { login: login.clone() }, vec![login], reply);
    }

    /// `NextIdleChannel`: refused while drops are mined; otherwise one batched stream call.
    fn next_idle_channel(&mut self, reply: Reply<()>) {
        if self.state.watch.as_ref().is_some_and(|w| w.mode == WatchMode::Drops) {
            let _ = reply.send(Err(FallError::MiningDrops));
            return;
        }
        let logins = self.state.points_settings.idle_channels.clone();
        if logins.is_empty() && self.state.session.is_some() {
            let _ = reply.send(Err(FallError::NoIdleChannelOnline));
            return;
        }
        self.start_points_move(IdlePurpose::Next, logins, reply);
    }

    /// A later wish of the person ends a move that still waits for Twitch.
    fn cancel_points_move(&mut self) {
        if let Some((_, reply)) = self.pending_points_move.take() {
            let _ = reply.send(Err(FallError::Cancelled));
        }
        if let Some(job) = self.points_move_job.take() {
            job.abort();
        }
    }

    /// Asks which of `logins` are live before a person's move to another points channel. A second
    /// move replaces the first.
    fn start_points_move(&mut self, purpose: IdlePurpose, logins: Vec<String>, reply: Reply<()>) {
        let Some(api) = self.state.session.as_ref().map(|s| s.api.clone()) else {
            let _ = reply.send(Err(FallError::NotSignedIn));
            return;
        };
        self.cancel_points_move();
        self.pending_points_move = Some((purpose.clone(), reply));
        let generation = self.state.generation;
        self.points_move_job = Some(self.spawn_job(JobKind::PointsMove, async move {
            let outcome = idle::check(api, logins).await;
            JobResult::IdleChecked { generation, purpose, outcome }
        }));
    }
}
