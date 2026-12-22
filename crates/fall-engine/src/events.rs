//! Reactions to PubSub events. Each handler changes the state and returns [`Effect`]s for the
//! actor to run.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use fall_model::dto::{HoldReason, WatchMode};
use fall_model::{Channel, Game, LogLevel, PubSubEvent};
use fall_points::PointsAction;

use crate::ahead;
use crate::channels::{channel_earns, channel_outranks};
use crate::claims;
use crate::consts::ONLINE_CONFIRM_DELAY;
use crate::progress;
use crate::state::EngineState;

/// Notification kinds that mean a drop is ready to claim.
const READY_NOTIFICATIONS: [&str; 2] =
    ["user_drop_reward_reminder_notification", "quests_viewer_reward_campaign_earned_emote"];

/// Work the actor does after an event.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// End the current step sleep now.
    Kick,
    /// Force a refresh on the next step (`last_refresh = zero`) and kick.
    ForceRefresh,
    /// Confirm a stream-up after `delay` with a stream check.
    ConfirmOnline { channel_id: String, login: String, delay: Duration },
    /// Claim a drop the websocket reported (already reserved in the ledger).
    ClaimFromWebsocket { drop_id: String, claim_id: String },
    /// Delete a reward notification.
    DeleteNotification { id: String },
    /// One beat on the watched channel after `CLAIM_BEAT_DELAY`, if it is still watched.
    BeatAfterClaim { channel_id: String },
    /// Store a claim row.
    StoreClaim(fall_model::store::ClaimRecord),
    /// Push the topic set again.
    SyncTopics,
    /// Run a points action.
    Points(PointsAction),
    /// Write one log line (the handlers get no `Logger`; the actor writes these).
    Log { level: LogLevel, message: String },
}

fn log(level: LogLevel, message: impl Into<String>) -> Effect {
    Effect::Log { level, message: message.into() }
}

/// Asks the next step to pick a channel again.
fn request_switch(state: &mut EngineState, message: String) -> Vec<Effect> {
    state.switch_requested = true;
    vec![log(LogLevel::Info, message), Effect::Kick]
}

fn watched_id(state: &EngineState) -> Option<&str> {
    state.watch.as_ref().map(|w| w.channel.id.as_str())
}

/// Applies `change` to the tracked copy and, when it is the watched channel, to the watch
/// copy too, so both always say the same.
fn update_channel(state: &mut EngineState, channel_id: &str, change: impl Fn(&mut Channel)) -> Option<Channel> {
    let tracked = state.tracked.get_mut(channel_id)?;
    change(tracked);
    let updated = tracked.clone();
    if let Some(watch) = state.watch.as_mut().filter(|w| w.channel.id == channel_id) {
        change(&mut watch.channel);
    }
    Some(updated)
}

/// Routes one decoded event to the handlers below or to `PointsState`.
pub fn on_event(state: &mut EngineState, event: PubSubEvent, now: DateTime<Utc>) -> Vec<Effect> {
    match event {
        PubSubEvent::DropProgress { drop_id, current_minutes, required_minutes } => {
            on_drop_progress(state, &drop_id, current_minutes, required_minutes, now)
        }
        PubSubEvent::DropClaim { drop_id, drop_instance_id } => on_drop_claim(state, &drop_id, &drop_instance_id),
        PubSubEvent::Notification { id, kind } => on_notification(state, &id, &kind),
        PubSubEvent::StreamUp { channel_id } => on_channel_state(state, &channel_id, true, None, now),
        PubSubEvent::StreamDown { channel_id } => on_channel_state(state, &channel_id, false, None, now),
        PubSubEvent::ViewCount { channel_id, viewers } => {
            on_channel_state(state, &channel_id, true, Some(viewers), now)
        }
        PubSubEvent::GameChanged { channel_id, game_id, game_name } => {
            on_channel_game(state, &channel_id, &game_id, &game_name)
        }
        // fall-pubsub already logs every connect and close where it happens.
        PubSubEvent::Connection(_) => Vec::new(),
        other => on_points_event(state, other, now),
    }
}

/// Channel points events go to `PointsState`; each action it returns becomes an effect.
fn on_points_event(state: &mut EngineState, event: PubSubEvent, now: DateTime<Utc>) -> Vec<Effect> {
    let settings = &state.points_settings;
    let points = &mut state.points;
    let actions = match event {
        PubSubEvent::ClaimAvailable { channel_id, claim_id } => {
            points.on_claim_available(&channel_id, &claim_id, settings)
        }
        PubSubEvent::PointsEarned(earned) => points.on_points_earned(&earned),
        PubSubEvent::PointsSpent { channel_id, balance } => points.on_points_spent(&channel_id, balance, now),
        PubSubEvent::Prediction { kind, event } => points.on_prediction(kind, event, settings, now),
        PubSubEvent::PredictionResult(result) => points.on_prediction_result(&result, now),
        _ => Vec::new(),
    };
    actions.into_iter().map(Effect::Points).collect()
}

/// A websocket `drop-progress` that moves a drop of the mined campaign is progress for the
/// watched drop channel: Twitch counts only the one channel the account watches.
fn on_drop_progress(
    state: &mut EngineState,
    drop_id: &str,
    current: i64,
    required: i64,
    now: DateTime<Utc>,
) -> Vec<Effect> {
    let inventory = Arc::make_mut(&mut state.inventory);
    if !progress::apply_drop_progress(inventory, drop_id, current, required) {
        return Vec::new();
    }
    let mined = state.campaign_id.as_deref().and_then(|id| state.inventory.iter().find(|c| c.id == id));
    let moved_mined = mined.is_some_and(|c| c.drops.iter().any(|d| d.id == drop_id && d.current_minutes == current));
    if moved_mined && let Some(watch) = state.watch.as_ref().filter(|w| w.mode == WatchMode::Drops) {
        state.streak.restart(&watch.channel.id, now);
    }
    let inventory = &state.inventory;
    let line = inventory.iter().find_map(|campaign| {
        let drop = campaign.drops.iter().find(|d| d.id == drop_id && d.current_minutes == current)?;
        Some(format!(
            "Drop progress from websocket: {} ({}, {}/{})",
            drop.name, campaign.game.name, current, drop.required_minutes
        ))
    });
    line.map(|message| vec![log(LogLevel::Call, message)]).unwrap_or_default()
}

/// Stream up, down or viewer count of a tracked channel. Untracked
/// channels are ignored. A viewer change only updates the count; the planner compares the
/// counts on the next step.
pub fn on_channel_state(
    state: &mut EngineState,
    channel_id: &str,
    online: bool,
    viewers: Option<i64>,
    now: DateTime<Utc>,
) -> Vec<Effect> {
    let Some(known) = state.tracked.get(channel_id).cloned() else {
        return Vec::new();
    };
    if !online {
        return on_offline(state, &known, now);
    }
    if known.online {
        if let Some(count) = viewers.filter(|count| *count > 0) {
            update_channel(state, channel_id, |ch| ch.viewers = count);
        }
        return Vec::new();
    }
    // stream-up arrives before the stream is live, so it is confirmed later.
    if !state.pending_online.insert(channel_id.to_owned()) {
        return Vec::new();
    }
    vec![Effect::ConfirmOnline { channel_id: channel_id.to_owned(), login: known.login, delay: ONLINE_CONFIRM_DELAY }]
}

fn on_offline(state: &mut EngineState, known: &Channel, now: DateTime<Utc>) -> Vec<Effect> {
    state.pending_online.remove(&known.id);
    update_channel(state, &known.id, |ch| {
        ch.online = false;
        ch.viewers = 0;
    });
    let Some(watch) = state.watch.as_ref().filter(|w| w.channel.id == known.id) else {
        return Vec::new();
    };
    if watch.mode == WatchMode::Points {
        // The next step looks from the top again: channels before drops, drops, idle list.
        state.idle.online.insert(known.login.to_lowercase(), false);
        ahead::stream_ended(state, &known.login, now);
        state.watch = None;
        state.idle.last_walk = None;
        state.idle.last_ahead_check = None;
        state.idle.failing_since = None;
        return vec![log(LogLevel::Info, format!("{} went offline", known.display_name)), Effect::Kick];
    }
    request_switch(state, format!("{} went offline, picking another channel", known.display_name))
}

/// Result of a stream-up confirmation.
pub fn on_online_confirmed(
    state: &mut EngineState,
    channel_id: &str,
    answer: Result<fall_model::Channel, String>,
    now: DateTime<Utc>,
) -> Vec<Effect> {
    // A stream-down or a rebuilt tracked set cancelled the check meanwhile.
    if !state.pending_online.remove(channel_id) || !state.tracked.contains_key(channel_id) {
        return Vec::new();
    }
    let fresh = match answer {
        Ok(fresh) => fresh,
        Err(error) => {
            let name = state.tracked.get(channel_id).map(|c| c.display_name.clone()).unwrap_or_default();
            return vec![log(LogLevel::Warning, format!("stream check for {name} failed: {error}"))];
        }
    };
    let Some(known) = update_channel(state, channel_id, |ch| {
        ch.online = fresh.online;
        ch.viewers = fresh.viewers;
        if !fresh.game.id.is_empty() || !fresh.game.slug.is_empty() {
            ch.game = fresh.game.clone();
        }
        if !fresh.display_name.is_empty() {
            ch.display_name = fresh.display_name.clone();
        }
    }) else {
        return Vec::new();
    };
    let name = known.display_name.clone();
    let watching = state.watch.clone();
    let watching_this = watching.as_ref().is_some_and(|w| w.channel.id == channel_id);
    if watching_this && !known.online {
        return request_switch(state, format!("{name} never went live, picking another channel"));
    }
    if watching_this || !known.online {
        return Vec::new();
    }
    let Some(watch) = watching else {
        return request_switch(state, format!("{name} is online, picking a channel"));
    };
    if watch.mode == WatchMode::Points {
        if ahead::holds(state, now) {
            return Vec::new();
        }
        // Any watchable drop channel ends idle watching.
        let earns = state
            .ranked
            .iter()
            .filter_map(|id| state.inventory.iter().find(|c| &c.id == id))
            .any(|campaign| channel_earns(&known, campaign, now));
        return if earns { request_switch(state, format!("{name} is online, picking a channel")) } else { Vec::new() };
    }
    let manual = state.manual_campaign.is_some() && state.manual_campaign == state.campaign_id;
    if manual || !channel_outranks(&known, &watch.channel, &state.settings.priority) {
        return Vec::new();
    }
    request_switch(state, format!("{name} is online and outranks {}", watch.channel.display_name))
}

/// A broadcast settings change: slug cleared; the watched channel switching
/// game requests a switch.
pub fn on_channel_game(state: &mut EngineState, channel_id: &str, game_id: &str, game_name: &str) -> Vec<Effect> {
    let Some(previous) = state.tracked.get(channel_id).map(|c| c.game.id.clone()) else {
        return Vec::new();
    };
    // The event carries no slug, so the channel stops earning slug-matched campaigns until
    // the next refresh gathers it again.
    let game = Game { id: game_id.to_owned(), name: game_name.to_owned(), ..Game::default() };
    let Some(known) = update_channel(state, channel_id, |ch| ch.game = game.clone()) else {
        return Vec::new();
    };
    let mined = state.watch.as_ref().is_some_and(|w| w.channel.id == channel_id && w.mode == WatchMode::Drops);
    if previous == game_id || !mined {
        return Vec::new();
    }
    request_switch(state, format!("{} now plays {}, picking another channel", known.display_name, game_name))
}

/// A websocket `drop-claim`: needs a session and a claim ID; reserves the drop in the ledger.
pub fn on_drop_claim(state: &mut EngineState, drop_id: &str, claim_id: &str) -> Vec<Effect> {
    if state.session.is_none() || claim_id.is_empty() {
        return Vec::new();
    }
    let Some(guard) = state.claims.try_reserve(drop_id) else {
        return Vec::new();
    };
    if !state.inventory.iter().any(|c| c.drops.iter().any(|d| d.id == drop_id)) {
        // The reservation is held until the next refresh starts, which then claims the drop if
        // the inventory has it.
        state.unknown_claims.insert(drop_id.to_owned(), guard);
        return Vec::new();
    }
    state.pending_claims.insert(drop_id.to_owned(), guard);
    vec![Effect::ClaimFromWebsocket { drop_id: drop_id.to_owned(), claim_id: claim_id.to_owned() }]
}

/// Result of a websocket claim: success marks the inventory, re-chooses after the claim,
/// stores the claim and schedules the post-claim beat; failure releases the reservation.
pub fn on_websocket_claimed(
    state: &mut EngineState,
    drop_id: &str,
    outcome: Result<bool, String>,
    now: DateTime<Utc>,
) -> Vec<Effect> {
    // The job held the guard: it committed on success and released on anything else.
    match outcome {
        Err(error) => return vec![log(LogLevel::Warning, format!("claim from websocket failed: {error}"))],
        Ok(false) => return Vec::new(),
        Ok(true) => {}
    }
    let Some(record) = claims::claim_record(&state.inventory, drop_id, &state.reward_images, now) else {
        return Vec::new();
    };
    let previous = state.campaign_id.clone();
    let ranked = Arc::clone(&state.ranked);
    let (campaign_id, next_drop, moved) = claims::after_claim(
        Arc::make_mut(&mut state.inventory).as_mut_slice(),
        &ranked,
        previous.as_deref(),
        state.drop_id.as_deref(),
        drop_id,
        now,
    );
    if campaign_id != previous {
        state.hold = HoldReason::None;
    }
    state.campaign_id = campaign_id;
    state.drop_id = next_drop;
    let mut effects = vec![log(LogLevel::Info, format!("claimed drop: {} ({})", record.drop_name, record.game))];
    effects.extend(moved.map(|line| log(LogLevel::Info, line)));
    effects.push(Effect::StoreClaim(record));
    if let Some(channel_id) = watched_id(state) {
        effects.push(Effect::BeatAfterClaim { channel_id: channel_id.to_owned() });
    }
    effects
}

/// A reward notification of kind `user_drop_reward_reminder_notification` or
/// `quests_viewer_reward_campaign_earned_emote` forces a refresh and deletes it.
pub fn on_notification(state: &mut EngineState, id: &str, kind: &str) -> Vec<Effect> {
    if !READY_NOTIFICATIONS.contains(&kind) {
        return Vec::new();
    }
    let mut effects =
        vec![log(LogLevel::Info, "Twitch reports a ready drop, refreshing the inventory"), Effect::ForceRefresh];
    if state.session.is_some() && !id.is_empty() {
        effects.push(Effect::DeleteNotification { id: id.to_owned() });
    }
    effects
}
