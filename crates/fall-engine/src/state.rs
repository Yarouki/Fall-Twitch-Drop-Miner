//! [`EngineState`]: everything the actor owns. Plain data plus the client handle.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use fall_model::dto::{HoldReason, MinerState, WatchMode};
use fall_model::time::zero_time;
use fall_model::{AccessToken, Campaign, Channel, Identity, PointsSettings, Settings, TwitchApi};
use fall_points::PointsState;

use crate::claims::{ClaimGuard, ClaimLedger};
use crate::consts::REFRESH_INTERVAL;
use crate::progress::SilentStreak;

/// The one watched channel and why it is watched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch {
    pub channel: Channel,
    /// `Drops` or `Points`; never `None` inside a `Watch`.
    pub mode: WatchMode,
    /// When this channel was moved to.
    pub since: DateTime<Utc>,
}

/// The stream a person started for its channel points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointsPick {
    /// Lowercase.
    pub login: String,
    pub display_name: String,
    /// Since when every check found it offline.
    pub offline_since: Option<DateTime<Utc>>,
}

/// Bookkeeping of the channels watched for points. The rules are in [`crate::ahead`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdleState {
    /// The stream a person started; it comes before everything else.
    pub pick: Option<PointsPick>,
    /// Marked channels a person left for drops; each counts again once its stream has ended.
    pub left: HashSet<String>,
    /// Lowercase login to the end of the time in which the channel does not come before drops: its
    /// stream just ended, or it takes no beats.
    pub behind_until: HashMap<String, DateTime<Utc>>,
    /// When the last check of the channels that come before drops answered.
    pub last_ahead_check: Option<DateTime<Utc>>,
    /// Last walk of the whole list.
    pub last_walk: Option<DateTime<Utc>>,
    /// Last check of the channels above the watched idle channel.
    pub last_upgrade_check: Option<DateTime<Utc>>,
    /// While idle-watching with a campaign present, the last search for a drop channel.
    pub last_drop_check: Option<DateTime<Utc>>,
    /// First failed beat of the current idle channel in a row.
    pub failing_since: Option<DateTime<Utc>>,
    /// Lowercase login to last known online state.
    pub online: HashMap<String, bool>,
    /// The watched idle channel was picked by hand ("next idle channel"); no automatic move
    /// up the list until the list is walked again.
    pub manual_pick: bool,
}

/// The signed-in session. `None` in [`EngineState::session`] means signed out.
#[derive(Clone)]
pub struct Session {
    pub api: Arc<dyn TwitchApi>,
    pub identity: Identity,
    /// Kept for PubSub LISTEN frames; never logged.
    pub token: AccessToken,
}

/// Everything the actor owns.
pub struct EngineState {
    pub session: Option<Session>,
    /// A token row exists in the store (it can exist while the session is gone after a 401).
    pub token_stored: bool,
    pub token_updated_at: Option<DateTime<Utc>>,
    /// Twitch refused the stored token. Cleared by the next session or by a sign-out.
    pub token_rejected: bool,
    /// Bumped on sign-in, sign-out, stop and reload; job results of an older generation are
    /// dropped.
    pub generation: u64,

    pub settings: Settings,
    pub points_settings: PointsSettings,
    /// From one refresh to the next.
    pub refresh_interval: Duration,
    /// Stop was pressed in this run. Never stored: every launch mines.
    pub stopped: bool,

    pub state: MinerState,
    pub detail: String,
    pub last_error: String,
    /// Consecutive failed steps, for the backoff.
    pub failures: u32,
    /// The stored token could not be checked because the network failed at boot; a connect
    /// retry is scheduled with the step backoff. Only a token Twitch rejects signs out.
    pub reconnecting: bool,
    /// The stored token is being checked with Twitch and no session exists yet.
    pub connecting: bool,

    /// The owned inventory. Ranking and selection refer to it by ID.
    pub inventory: Arc<Vec<Campaign>>,
    pub inventory_updated_at: DateTime<Utc>,
    pub reward_images: Arc<HashMap<String, String>>,
    pub ranked: Arc<Vec<String>>,
    pub last_refresh: DateTime<Utc>,
    /// Drop ID to claimed flag at the previous refresh (grant detection).
    pub claim_baseline: HashMap<String, bool>,
    pub claims: Arc<ClaimLedger>,
    /// Websocket claims reserved by an event and not yet handed to their job. The guard moves
    /// into the job, so an aborted job releases the drop.
    pub pending_claims: HashMap<String, ClaimGuard>,
    /// Websocket claims for drops the inventory does not hold yet. They are released when the
    /// next refresh starts, so that refresh can claim the drop once the inventory lists it.
    pub unknown_claims: HashMap<String, ClaimGuard>,

    pub campaign_id: Option<String>,
    pub drop_id: Option<String>,
    pub hold: HoldReason,
    pub manual_campaign: Option<String>,
    /// The channel a person picked. It outlives a settings change, is never left for viewers,
    /// and is over once the miner moves to another channel.
    pub manual_channel: Option<String>,
    pub watch: Option<Watch>,
    pub switch_requested: bool,

    /// Tracked channels by ID, at most `MAX_TRACKED_CHANNELS`, the watched one included.
    pub tracked: HashMap<String, Channel>,
    pub silent_until: HashMap<String, DateTime<Utc>>,
    /// Channels left for silence since the sign-in. Viewers alone never bring the miner back to
    /// one: it would lose the same minutes again every time.
    pub went_silent: HashSet<String>,
    /// Channels with a pending stream-up confirmation.
    pub pending_online: HashSet<String>,
    pub streak: SilentStreak,
    /// Campaign ID to consecutive scans without a channel.
    pub unwatchable: HashMap<String, u32>,
    /// Campaigns already warned about as unfinishable.
    pub unfinishable_warned: HashSet<String>,
    pub last_heartbeat: DateTime<Utc>,
    /// A beat job is in flight (filler, post-claim or mining pass).
    pub beat_in_flight: bool,

    pub idle: IdleState,
    pub points: PointsState,
}

impl EngineState {
    /// A fresh state before the store is read: signed out, default settings.
    pub fn new() -> Self {
        Self {
            session: None,
            token_stored: false,
            token_updated_at: None,
            token_rejected: false,
            generation: 0,
            settings: Settings::default(),
            points_settings: PointsSettings::default(),
            refresh_interval: REFRESH_INTERVAL,
            stopped: false,
            state: MinerState::LoggedOut,
            detail: "waiting for login".to_owned(),
            last_error: String::new(),
            failures: 0,
            reconnecting: false,
            connecting: false,
            inventory: Arc::new(Vec::new()),
            inventory_updated_at: zero_time(),
            reward_images: Arc::new(HashMap::new()),
            ranked: Arc::new(Vec::new()),
            last_refresh: zero_time(),
            claim_baseline: HashMap::new(),
            claims: Arc::new(ClaimLedger::default()),
            pending_claims: HashMap::new(),
            unknown_claims: HashMap::new(),
            campaign_id: None,
            drop_id: None,
            hold: HoldReason::None,
            manual_campaign: None,
            manual_channel: None,
            watch: None,
            switch_requested: false,
            tracked: HashMap::new(),
            silent_until: HashMap::new(),
            went_silent: HashSet::new(),
            pending_online: HashSet::new(),
            streak: SilentStreak::default(),
            unwatchable: HashMap::new(),
            unfinishable_warned: HashSet::new(),
            last_heartbeat: zero_time(),
            beat_in_flight: false,
            idle: IdleState::default(),
            points: PointsState::default(),
        }
    }
}

impl EngineState {
    /// Forgets every claim reservation and the ledger (sign-in, reload, stop). The guards go
    /// first, so none of them releases an ID reserved again after the clear.
    pub fn clear_claims(&mut self) {
        for (_, guard) in self.unknown_claims.drain() {
            guard.commit();
        }
        self.claims.clear();
    }
}

impl Default for EngineState {
    fn default() -> Self {
        Self::new()
    }
}
