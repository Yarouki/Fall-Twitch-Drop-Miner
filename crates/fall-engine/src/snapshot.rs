//! [`Snapshot`]: what readers see. Built by the actor after every change and published on a
//! watch channel. Large parts are `Arc`s shared with the state, so a snapshot is cheap.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use fall_model::dto::{HoldReason, MinerState, WatchMode, WatchReason};
use fall_model::time::zero_time;
use fall_model::{Campaign, Channel, Drop, Identity, PointsSettings, Settings};
use fall_points::PointsState;

use crate::state::EngineState;
use crate::{ahead, channels};

/// A consistent, immutable view of the engine.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The boot has read the store. Before that the sign-in fields say nothing: a stored
    /// token is not known yet.
    pub booted: bool,
    pub state: MinerState,
    pub detail: String,
    pub identity: Option<Identity>,
    /// A token row exists.
    pub signed_in: bool,
    pub token_updated_at: Option<DateTime<Utc>>,
    /// Twitch refused the stored token.
    pub token_rejected: bool,
    /// The actor task is alive.
    pub running: bool,
    pub stopped: bool,
    pub watch_mode: WatchMode,
    pub watch_reason: WatchReason,
    pub channel: Option<Channel>,
    pub campaign: Option<Campaign>,
    pub drop: Option<Drop>,
    pub hold_reason: HoldReason,
    pub manual_campaign: Option<String>,
    pub ranked: Arc<Vec<String>>,
    pub last_heartbeat: DateTime<Utc>,
    pub last_refresh: DateTime<Utc>,
    pub last_error: String,
    pub settings: Settings,
    pub points_settings: PointsSettings,
    /// Tracked channels in view order (online, viewers, name).
    pub tracked: Vec<Channel>,
    pub inventory: Arc<Vec<Campaign>>,
    pub inventory_updated_at: DateTime<Utc>,
    pub reward_images: Arc<HashMap<String, String>>,
    pub points: PointsState,
    /// Idle-list login to last known online state.
    pub idle_online: HashMap<String, bool>,
}

impl Snapshot {
    /// The snapshot published before the store is read.
    pub fn initial() -> Self {
        Self {
            booted: false,
            state: MinerState::LoggedOut,
            detail: "waiting for login".to_owned(),
            identity: None,
            signed_in: false,
            token_updated_at: None,
            token_rejected: false,
            running: true,
            stopped: false,
            watch_mode: WatchMode::None,
            watch_reason: WatchReason::None,
            channel: None,
            campaign: None,
            drop: None,
            hold_reason: HoldReason::None,
            manual_campaign: None,
            ranked: Arc::new(Vec::new()),
            last_heartbeat: zero_time(),
            last_refresh: zero_time(),
            last_error: String::new(),
            settings: Settings::default(),
            points_settings: PointsSettings::default(),
            tracked: Vec::new(),
            inventory: Arc::new(Vec::new()),
            inventory_updated_at: zero_time(),
            reward_images: Arc::new(HashMap::new()),
            points: PointsState::default(),
            idle_online: HashMap::new(),
        }
    }

    /// Builds a snapshot from the state: the current campaign and drop are copied out of the
    /// inventory by ID, tracked channels sorted with `channels::sort_for_view`.
    pub fn from_state(state: &EngineState) -> Self {
        let campaign = state.campaign_id.as_ref().and_then(|id| state.inventory.iter().find(|c| &c.id == id)).cloned();
        let drop = state
            .drop_id
            .as_ref()
            .and_then(|id| state.inventory.iter().flat_map(|c| c.drops.iter()).find(|d| &d.id == id))
            .cloned();
        let mut tracked: Vec<Channel> = state.tracked.values().cloned().collect();
        channels::sort_for_view(&mut tracked);
        Self {
            booted: true,
            state: state.state,
            detail: state.detail.clone(),
            identity: state.session.as_ref().map(|session| session.identity.clone()),
            signed_in: state.token_stored,
            token_updated_at: state.token_updated_at,
            token_rejected: state.token_rejected,
            running: true,
            stopped: state.stopped,
            watch_mode: state.watch.as_ref().map_or(WatchMode::None, |watch| watch.mode),
            watch_reason: ahead::watch_reason(state),
            channel: state.watch.as_ref().map(|watch| watch.channel.clone()),
            campaign,
            drop,
            hold_reason: state.hold,
            manual_campaign: state.manual_campaign.clone(),
            ranked: Arc::clone(&state.ranked),
            last_heartbeat: state.last_heartbeat,
            last_refresh: state.last_refresh,
            last_error: state.last_error.clone(),
            settings: state.settings.clone(),
            points_settings: state.points_settings.clone(),
            tracked,
            inventory: Arc::clone(&state.inventory),
            inventory_updated_at: state.inventory_updated_at,
            reward_images: Arc::clone(&state.reward_images),
            points: state.points.clone(),
            idle_online: state.idle.online.clone(),
        }
    }
}
