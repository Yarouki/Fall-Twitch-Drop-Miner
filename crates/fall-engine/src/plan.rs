//! The step planner: what the miner does next, as a pure function of its state. The actor runs
//! the plan; a plan with network work becomes a job.

use std::time::Duration;

use chrono::{DateTime, Utc};
use fall_model::dto::{MinerState, WatchMode};
use fall_model::{Campaign, Channel};
use fall_points::consts::IDLE_RECHECK_INTERVAL;

use crate::ahead;
use crate::channels::{best_tracked_channel, busiest, campaign_pick_order, channel_earns, clearly_busier};
use crate::consts::{
    AHEAD_RECHECK, BUSIER_AFTER, FAILURE_BACKOFF_FIRST, FAILURE_BACKOFF_MAX, IDLE_DROP_RECHECK, LOGGED_OUT_SLEEP,
    NO_CAMPAIGN_SLEEP, NO_LIVE_CHANNEL_SLEEP, STOPPED_SLEEP,
};
use crate::state::{EngineState, Watch};

/// Detail while none of the channels watched for points is live.
pub const IDLE_NONE_ONLINE: &str = "none of your channels is live";
/// Detail while the stored token is checked at launch, before the first inventory.
pub const CONNECTING_DETAIL: &str = "connecting to Twitch";

/// What the next step does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepPlan {
    /// Set state and detail, then sleep. Stopped (15 s), signed out (30 s), no campaign and
    /// nothing idle (30 s), no live channel and nothing idle (60 s).
    Wait { state: MinerState, detail: String, sleep: Duration },
    /// Run the refresh job.
    Refresh,
    /// One mining pass on the watched drop channel (beat, progress, verdict).
    Mine,
    /// Switch to a tracked channel found without a network call, then mine.
    Switch { channel: Channel, campaign_id: String },
    /// Walk every campaign for any live channel (job).
    PickAnyChannel,
    /// Ask which of the channels that come before drops are live (job).
    AheadCheck,
    /// Walk the idle list for the first online channel (job).
    IdleWalk,
    /// Check the points channels ranked above the watched one (job).
    IdleUpgradeCheck,
    /// One beat on the channel watched for points.
    IdleBeat,
}

impl StepPlan {
    /// True when this step uses up the switch request. A refresh, a check of the points channels, a
    /// stop and a missing sign-in leave it for a later step.
    pub fn consumes_switch(&self) -> bool {
        match self {
            // Neither looks at the drop channel, so a request to leave it is still open after them.
            Self::Refresh | Self::AheadCheck => false,
            Self::Wait { state, .. } => !matches!(state, MinerState::Stopped | MinerState::LoggedOut),
            _ => true,
        }
    }

    fn wait(state: MinerState, detail: &str, sleep: Duration) -> Self {
        Self::Wait { state, detail: detail.to_owned(), sleep }
    }
}

fn elapsed(since: Option<DateTime<Utc>>, now: DateTime<Utc>, period: Duration) -> bool {
    since.is_none_or(|at| (now - at).to_std().is_ok_and(|gone| gone >= period))
}

/// The first case that applies: stopped, signed out, refresh due, a channel that comes before
/// drops ([`ahead`]), no campaign (idle branch), keep mining the channel that still earns unless a clearly busier one is live, busiest
/// tracked channel, any channel. While a campaign exists but no channel is live, an idle
/// channel keeps being watched between drop searches (every `IDLE_DROP_RECHECK`) and is never
/// torn down by a refresh that finds nothing.
pub fn plan_step(state: &EngineState, now: DateTime<Utc>) -> StepPlan {
    if state.stopped {
        return StepPlan::wait(MinerState::Stopped, "stopped", STOPPED_SLEEP);
    }
    if state.session.is_none() && state.reconnecting {
        return StepPlan::wait(MinerState::Error, &state.last_error, LOGGED_OUT_SLEEP);
    }
    if state.session.is_none() && state.connecting {
        return StepPlan::wait(MinerState::Fetching, CONNECTING_DETAIL, LOGGED_OUT_SLEEP);
    }
    if state.session.is_none() {
        return StepPlan::wait(MinerState::LoggedOut, "waiting for a sign-in", LOGGED_OUT_SLEEP);
    }
    if needs_refresh(state, now) {
        return StepPlan::Refresh;
    }
    if let Some(plan) = points_plan(state, now, &ahead::candidates(state, now)) {
        return plan;
    }
    if elapsed(state.idle.last_ahead_check, now, AHEAD_RECHECK) && !ahead::to_check(state, now).is_empty() {
        return StepPlan::AheadCheck;
    }
    if ahead::waits(state, now) {
        return StepPlan::wait(MinerState::Idle, IDLE_NONE_ONLINE, NO_CAMPAIGN_SLEEP);
    }
    let Some(campaign) = state.campaign_id.as_ref().and_then(|id| state.inventory.iter().find(|c| &c.id == id)) else {
        return idle_plan(state, now, StepPlan::wait(MinerState::Idle, "no campaign available", NO_CAMPAIGN_SLEEP));
    };
    if !state.switch_requested
        && let Some(watch) = state.watch.as_ref().filter(|w| w.mode == WatchMode::Drops)
        && channel_earns(&watch.channel, campaign, now)
    {
        return match busier_channel(state, watch, campaign, now) {
            Some(channel) => StepPlan::Switch { channel, campaign_id: campaign.id.clone() },
            None => StepPlan::Mine,
        };
    }
    let order = campaign_pick_order(
        &state.inventory,
        &state.ranked,
        state.campaign_id.as_deref(),
        state.manual_campaign.as_deref(),
        &state.settings,
    );
    let tracked: Vec<Channel> = state.tracked.values().cloned().collect();
    let by_hand = state.manual_channel.as_deref();
    if let Some((channel, campaign_id)) =
        best_tracked_channel(&state.inventory, &order, &tracked, by_hand, &state.silent_until, now)
    {
        return StepPlan::Switch { channel, campaign_id };
    }
    let idle_configured = !state.points_settings.idle_channels.is_empty();
    if idle_configured && !elapsed(state.idle.last_drop_check, now, IDLE_DROP_RECHECK) {
        return idle_plan(state, now, StepPlan::wait(MinerState::Idle, "no live channel found", NO_LIVE_CHANNEL_SLEEP));
    }
    StepPlan::PickAnyChannel
}

/// The channel to move to in the middle of a drop: the busiest live one of the same campaign,
/// when it is [`clearly_busier`] and the watched channel had its [`BUSIER_AFTER`]. A channel
/// picked by hand stays, and one that was silent before is not worth its viewers.
fn busier_channel(state: &EngineState, watch: &Watch, campaign: &Campaign, now: DateTime<Utc>) -> Option<Channel> {
    let by_hand = state.manual_channel.as_ref() == Some(&watch.channel.id);
    if by_hand || now - watch.since < BUSIER_AFTER {
        return None;
    }
    let live = state.tracked.values().filter(|channel| {
        channel.online && !state.went_silent.contains(&channel.id) && channel_earns(channel, campaign, now)
    });
    busiest(live).filter(|channel| clearly_busier(channel, &watch.channel)).cloned()
}

/// The step on a watched points channel of `list`: a beat, or first a look at the channels above
/// it. `None` when no channel of `list` is watched.
fn points_plan(state: &EngineState, now: DateTime<Utc>, list: &[String]) -> Option<StepPlan> {
    ahead::watched_place(state, list)?;
    let look_up =
        elapsed(state.idle.last_upgrade_check, now, IDLE_RECHECK_INTERVAL) && !ahead::to_look_up(state, now).is_empty();
    Some(if look_up { StepPlan::IdleUpgradeCheck } else { StepPlan::IdleBeat })
}

/// The idle branch: `fallback` when the idle list is empty.
fn idle_plan(state: &EngineState, now: DateTime<Utc>, fallback: StepPlan) -> StepPlan {
    let list = &state.points_settings.idle_channels;
    if list.is_empty() {
        return fallback;
    }
    match points_plan(state, now, list) {
        Some(plan) => plan,
        None if elapsed(state.idle.last_walk, now, IDLE_RECHECK_INTERVAL) => StepPlan::IdleWalk,
        None => StepPlan::wait(MinerState::Idle, IDLE_NONE_ONLINE, NO_CAMPAIGN_SLEEP),
    }
}

/// True when `last_refresh` is unset or older than the refresh interval.
pub fn needs_refresh(state: &EngineState, now: DateTime<Utc>) -> bool {
    fall_model::time::is_unset(state.last_refresh) || elapsed(Some(state.last_refresh), now, state.refresh_interval)
}

/// 15 s for n <= 1, doubling, capped at 300 s.
pub fn failure_backoff(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    FAILURE_BACKOFF_FIRST.saturating_mul(1 << doublings).min(FAILURE_BACKOFF_MAX)
}
