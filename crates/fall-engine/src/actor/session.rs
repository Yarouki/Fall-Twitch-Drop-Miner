//! Boot, sign-in, reload and sign-out results.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fall_model::dto::{HoldReason, MinerState, SignOutResult};
use fall_model::{AccessToken, ClientConfig, FallError, LogLevel, Result, TwitchApi};

use super::{Actor, store_call};
use crate::command::Reply;
use crate::jobs::ConnectPurpose;
use crate::plan::{self, CONNECTING_DETAIL};
use crate::progress::SilentStreak;
use crate::state::{IdleState, Session};

/// How many stored bets the book reads at start, so a restart never bets twice.
const REMEMBERED_BETS: u32 = 500;

/// Twitch judged the token itself (a 401 or a refused validation), as opposed to a network
/// failure that says nothing about it.
fn rejects_token(error: &FallError) -> bool {
    matches!(error, FallError::Unauthorized | FallError::InvalidToken(_))
}

impl Actor {
    /// Loads settings, points settings, past bets and the token; connects when a token exists.
    pub(super) async fn boot(&mut self) {
        match store_call(self.deps.store.load_settings()).await {
            Ok(stored) => self.state.settings = stored,
            Err(error) => self.log(LogLevel::Warning, format!("could not read the settings: {error}")),
        }
        match store_call(self.deps.store.load_points_settings()).await {
            Ok(stored) => self.state.points_settings = stored,
            Err(error) => self.log(LogLevel::Warning, format!("could not read the points settings: {error}")),
        }
        match store_call(self.deps.store.predictions(REMEMBERED_BETS)).await {
            Ok(records) => self.state.points.book.remember_bets(&records),
            Err(error) => self.log(LogLevel::Warning, format!("could not read the stored bets: {error}")),
        }
        match store_call(self.deps.store.load_token()).await {
            Ok(Some(stored)) => {
                self.state.token_stored = true;
                self.state.token_updated_at = Some(stored.updated_at);
                self.connect_stored(stored.token).await;
            }
            Ok(None) => {}
            Err(error) => self.log(LogLevel::Warning, format!("could not read the token: {error}")),
        }
    }

    /// Connects the stored token like the boot does. The handle is kept like a retry's, so a
    /// sign-in during this connect can end it. Until Twitch answers the miner reads as
    /// fetching, so a launch never looks signed out or idle.
    pub(super) async fn connect_stored(&mut self, token: AccessToken) {
        if self.state.session.is_none() {
            self.state.connecting = true;
            if !self.state.stopped {
                self.set_state(MinerState::Fetching, CONNECTING_DETAIL);
            }
        }
        let connect = self.spawn_connect(token, ConnectPurpose::Boot).await;
        self.boot_retry = Some(connect);
    }

    /// What the Twitch client needs besides the token: the device ID, read once.
    pub(super) async fn client_config(&mut self) -> ClientConfig {
        if self.device_id.is_none() {
            match store_call(self.deps.store.device_id()).await {
                Ok(id) => self.device_id = Some(id),
                Err(error) => self.log(LogLevel::Warning, format!("could not read the device ID: {error}")),
            }
        }
        ClientConfig { device_id: self.device_id.clone().unwrap_or_default() }
    }

    pub(super) async fn on_connected(
        &mut self,
        epoch: u64,
        purpose: ConnectPurpose,
        token: AccessToken,
        outcome: Result<Arc<dyn TwitchApi>>,
    ) {
        if epoch != self.session_epoch {
            match purpose {
                ConnectPurpose::Boot => {}
                ConnectPurpose::SignIn(reply) => {
                    let _ = reply.send(Err(FallError::Cancelled));
                }
                ConnectPurpose::Reload(reply) => {
                    let _ = reply.send(Err(FallError::Cancelled));
                }
            }
            return;
        }
        match purpose {
            ConnectPurpose::Boot => match outcome {
                Ok(api) => self.install_session(api, token).await,
                Err(error) if rejects_token(&error) => self.reject_token(&format!("login failed: {error}")).await,
                Err(error) => self.retry_boot(token, error).await,
            },
            ConnectPurpose::SignIn(reply) => self.finish_sign_in(reply, token, outcome).await,
            ConnectPurpose::Reload(reply) => {
                let result = match outcome {
                    Ok(api) => {
                        self.install_session(api, token).await;
                        self.log(LogLevel::Info, "reloaded from the stored token");
                        Ok(())
                    }
                    Err(error) => {
                        self.log(LogLevel::Warning, format!("reload failed: {error}"));
                        // A rejected token signs out and keeps the row; a network error keeps
                        // the session that still works.
                        if rejects_token(&error) {
                            self.reject_token(&format!("login failed: {error}")).await;
                        }
                        Err(error)
                    }
                };
                let _ = reply.send(result);
            }
        }
    }

    /// The network failed before Twitch could judge the stored token. Fall is a tray app that
    /// may start before the network is up, so it keeps the token and connects again with the
    /// step backoff (15 s doubling to 5 min) instead of signing out.
    async fn retry_boot(&mut self, token: AccessToken, error: FallError) {
        self.state.failures = self.state.failures.saturating_add(1);
        let delay = plan::failure_backoff(self.state.failures);
        self.state.last_error = error.to_string();
        self.state.reconnecting = true;
        self.state.connecting = false;
        if self.state.stopped {
            self.set_state(MinerState::Stopped, "stopped");
        } else {
            let detail = self.state.last_error.clone();
            self.set_state(MinerState::Error, detail);
        }
        self.log(LogLevel::Warning, format!("login failed: {error}; trying again in {} s", delay.as_secs()));
        let retry = self.spawn_connect_after(delay, token, ConnectPurpose::Boot).await;
        self.boot_retry = Some(retry);
    }

    /// Ends the boot connect or a scheduled retry: a new session or a sign-out replaces it.
    pub(super) fn cancel_boot_retry(&mut self) {
        if let Some(retry) = self.boot_retry.take() {
            retry.abort();
        }
        self.state.reconnecting = false;
        self.state.connecting = false;
    }

    /// Only a token Twitch accepted is stored; a rejected one leaves the stored one alone.
    async fn finish_sign_in(
        &mut self,
        reply: Reply<fall_model::Identity>,
        token: AccessToken,
        outcome: Result<Arc<dyn TwitchApi>>,
    ) {
        let api = match outcome {
            Ok(api) => api,
            Err(error) => {
                self.log(LogLevel::Warning, format!("sign-in rejected by Twitch: {error}"));
                let _ = reply.send(Err(error));
                // The sign-in ended the boot connect or its retry; the stored token may still
                // work, so it connects again instead of leaving Fall signed out.
                self.reconnect_stored().await;
                return;
            }
        };
        let now = self.now();
        if let Err(error) = store_call(self.deps.store.save_token(&token, now)).await {
            self.log(LogLevel::Error, format!("could not store the token: {error}"));
            let _ = reply.send(Err(error));
            return;
        }
        self.state.token_stored = true;
        self.state.token_updated_at = Some(now);
        let identity = api.identity().clone();
        self.install_session(api, token).await;
        self.log(LogLevel::Info, "signed in");
        let _ = reply.send(Ok(identity));
    }

    /// A new session starts from nothing and refreshes at once.
    pub(super) async fn install_session(&mut self, api: Arc<dyn TwitchApi>, token: AccessToken) {
        let identity = api.identity().clone();
        self.state.generation += 1;
        self.session_epoch += 1;
        self.cancel_boot_retry();
        self.abort_generation();
        self.close_pubsub().await;
        self.state.session = Some(Session { api, identity: identity.clone(), token });
        self.state.token_stored = true;
        self.state.token_rejected = false;
        if self.state.stopped {
            self.set_state(MinerState::Stopped, "stopped");
        } else {
            self.set_state(MinerState::Idle, "ready");
        }
        let state = &mut self.state;
        state.last_error.clear();
        state.failures = 0;
        state.inventory = Arc::new(Vec::new());
        state.ranked = Arc::new(Vec::new());
        state.reward_images = Arc::new(HashMap::new());
        state.campaign_id = None;
        state.drop_id = None;
        state.manual_campaign = None;
        state.manual_channel = None;
        state.hold = HoldReason::None;
        state.watch = None;
        state.switch_requested = false;
        state.tracked.clear();
        state.silent_until.clear();
        state.went_silent.clear();
        state.pending_online.clear();
        state.clear_claims();
        state.claim_baseline.clear();
        state.unwatchable.clear();
        state.unfinishable_warned = HashSet::new();
        state.streak = SilentStreak::default();
        state.idle = IdleState::default();
        state.last_refresh = fall_model::time::zero_time();
        // Without the account: people paste this file into public bug reports.
        self.log(LogLevel::Info, "login successful");
        self.open_pubsub();
        self.kick();
    }

    /// Twitch refused the stored token: sign out and say so in the status until the next
    /// session or a sign-out.
    pub(super) async fn reject_token(&mut self, reason: &str) {
        self.state.token_rejected = true;
        self.sign_out_engine(reason).await;
    }

    /// Drops the session, keeps the inventory list and the token row.
    pub(super) async fn sign_out_engine(&mut self, reason: &str) {
        self.state.session = None;
        self.state.generation += 1;
        self.session_epoch += 1;
        self.cancel_boot_retry();
        self.abort_generation();
        self.store_watch_time().await;
        if self.state.stopped {
            self.set_state(MinerState::Stopped, "stopped");
        } else {
            self.set_state(MinerState::LoggedOut, reason);
        }
        let state = &mut self.state;
        state.watch = None;
        state.campaign_id = None;
        state.drop_id = None;
        state.reward_images = Arc::new(HashMap::new());
        state.manual_campaign = None;
        state.manual_channel = None;
        state.hold = HoldReason::None;
        state.tracked.clear();
        state.pending_online.clear();
        self.close_pubsub().await;
        self.log(LogLevel::Warning, format!("not logged in: {reason}"));
    }

    /// The revoke finished: a failure is a warning, the row is deleted anyway, and the answer
    /// tells the caller whether Twitch confirmed the revoke.
    pub(super) async fn on_signed_out(&mut self, reply: Reply<SignOutResult>, outcome: Result<()>) {
        let revoked = match outcome {
            Ok(()) => true,
            Err(error) => {
                self.log(LogLevel::Warning, format!("could not revoke the token: {error}"));
                false
            }
        };
        if let Err(error) = store_call(self.deps.store.delete_token()).await {
            // The token may be revoked already, so the engine stops using it either way.
            self.log(LogLevel::Error, format!("could not delete the token: {error}"));
            self.sign_out_engine("signed out").await;
            let _ = reply.send(Err(error));
            return;
        }
        self.state.token_stored = false;
        self.state.token_updated_at = None;
        self.state.token_rejected = false;
        self.sign_out_engine("signed out").await;
        if revoked {
            self.log(LogLevel::Info, "signed out, the token was revoked");
        } else {
            self.log(LogLevel::Warning, "signed out locally, Twitch did not confirm the token was revoked");
        }
        let _ = reply.send(Ok(SignOutResult { ok: true, revoked }));
    }
}
