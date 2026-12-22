//! Which points channels come before drops right now, and why. Pure.
//!
//! In this order: the stream a person started, then the whole idle list while `points_first` is
//! on, else the channels marked "before drops". A drop channel a person picked beats them all.

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use fall_model::Channel;
use fall_model::dto::{WatchMode, WatchReason};

use crate::channels::{channel_earns, left_for_silence};
use crate::consts::{ENDED_COOLDOWN, PICK_GRACE};
use crate::state::{EngineState, PointsPick};

/// The drop channel a person picked is live, still earns and was not left for silence.
fn drop_by_hand(state: &EngineState, now: DateTime<Utc>) -> bool {
    let picked = state.manual_channel.as_ref().and_then(|id| state.tracked.get(id)).filter(|c| c.online);
    picked.is_some_and(|channel| {
        let mut ranked = state.ranked.iter().filter_map(|id| state.inventory.iter().find(|c| &c.id == id));
        !left_for_silence(&state.silent_until, &channel.id, now)
            && ranked.any(|campaign| channel_earns(channel, campaign, now))
    })
}

/// The logins to watch before any drop, best first.
pub fn candidates(state: &EngineState, now: DateTime<Utc>) -> Vec<String> {
    if drop_by_hand(state, now) {
        return Vec::new();
    }
    let settings = &state.points_settings;
    let picked = state.idle.pick.as_ref().map(|pick| &pick.login);
    let listed = settings.idle_channels.iter().filter(|login| {
        let marked = settings.before_drops.contains(login) && !state.idle.left.contains(*login);
        (settings.points_first || marked) && Some(*login) != picked
    });
    let behind = |login: &str| state.idle.behind_until.get(login).is_some_and(|until| now < *until);
    picked.into_iter().chain(listed).filter(|login| !behind(login)).cloned().collect()
}

/// `logins`, and behind them the marked channels a person left: a check asks about those too, because
/// they count again once their stream has ended.
fn with_left(state: &EngineState, mut logins: Vec<String>) -> Vec<String> {
    let left = state.points_settings.before_drops.iter().filter(|login| state.idle.left.contains(*login));
    for login in left {
        if !logins.contains(login) {
            logins.push(login.clone());
        }
    }
    logins
}

/// The logins one check asks Twitch about while none of the candidates is watched.
pub fn to_check(state: &EngineState, now: DateTime<Utc>) -> Vec<String> {
    with_left(state, candidates(state, now))
}

/// Points come first, none of the channels is live, and drops are off for that time. Without a
/// channel to wait for, Fall does not wait.
pub fn waits(state: &EngineState, now: DateTime<Utc>) -> bool {
    waits_for_a_channel(state) && !drop_by_hand(state, now)
}

fn waits_for_a_channel(state: &EngineState) -> bool {
    let settings = &state.points_settings;
    let any = !settings.idle_channels.is_empty() || state.idle.pick.is_some();
    settings.points_first && !settings.drops_while_offline && any
}

/// The place in `list` of the channel watched for points.
pub fn watched_place(state: &EngineState, list: &[String]) -> Option<usize> {
    let watch = state.watch.as_ref().filter(|w| w.mode == WatchMode::Points)?;
    list.iter().position(|login| login.eq_ignore_ascii_case(&watch.channel.login))
}

/// The watched points channel comes before every drop.
pub fn holds(state: &EngineState, now: DateTime<Utc>) -> bool {
    watched_place(state, &candidates(state, now)).is_some()
}

/// The channels that take over from the watched points channel once they are live: those above it
/// among the candidates, or on the idle list between drops. None while a person moved along the list.
pub fn above(state: &EngineState, now: DateTime<Utc>) -> Vec<String> {
    if state.idle.manual_pick {
        return Vec::new();
    }
    let up_to = |list: &[String]| watched_place(state, list).map(|place| list[..place].to_vec());
    up_to(&candidates(state, now)).or_else(|| up_to(&state.points_settings.idle_channels)).unwrap_or_default()
}

/// The logins one check asks Twitch about while a points channel is watched.
pub fn to_look_up(state: &EngineState, now: DateTime<Utc>) -> Vec<String> {
    with_left(state, above(state, now))
}

/// The watched points channel does not come before drops for the time of `cooldown`.
pub fn set_behind(state: &mut EngineState, login: &str, cooldown: Duration, now: DateTime<Utc>) {
    state.idle.behind_until.insert(login.to_lowercase(), now + cooldown);
}

/// The stream of a points channel ended. One started by hand has [`PICK_GRACE`] from now to come back.
pub fn stream_ended(state: &mut EngineState, login: &str, now: DateTime<Utc>) {
    if !holds(state, now) {
        return;
    }
    set_behind(state, login, ENDED_COOLDOWN, now);
    if let Some(pick) = state.idle.pick.as_mut().filter(|pick| pick.login.eq_ignore_ascii_case(login)) {
        pick.offline_since = Some(now);
    }
}

/// Takes in what a check saw of the `asked` logins: a marked channel a person left counts again
/// once it is offline, and a stream started by hand is over when it stays away for [`PICK_GRACE`].
/// Returns the line for the log when it is.
pub fn note_answer(
    state: &mut EngineState,
    asked: &[String],
    answer: &HashMap<String, Channel>,
    now: DateTime<Utc>,
) -> Option<String> {
    let live = |login: &str| answer.get(login).is_some_and(|channel| channel.online);
    // A login the answer leaves out was not looked at. Its stream may go on.
    let ended = |login: &String| answer.get(login).is_some_and(|channel| !channel.online);
    state.idle.left.retain(|login| !asked.contains(login) || !ended(login));
    let pick = state.idle.pick.as_mut().filter(|pick| asked.contains(&pick.login))?;
    if live(&pick.login) {
        pick.offline_since = None;
        return None;
    }
    if now - *pick.offline_since.get_or_insert(now) < PICK_GRACE {
        return None;
    }
    let line = format!("{} has not come back, so the stream started by hand is over", pick.display_name);
    state.idle.pick = None;
    Some(line)
}

/// A person started `channel` for its points.
pub fn start_by_hand(state: &mut EngineState, channel: &Channel) {
    let login = channel.login.to_lowercase();
    state.manual_channel = None;
    state.idle.left.remove(&login);
    state.idle.behind_until.remove(&login);
    state.idle.pick = Some(PointsPick { login, display_name: channel.display_name.clone(), offline_since: None });
}

/// A person put points first. A stream they started goes on; a drop channel they picked does not.
pub fn put_points_first(state: &mut EngineState) {
    state.manual_channel = None;
    state.idle.left.clear();
}

/// A person went for drops: the stream started by hand is over, and every marked channel waits
/// for its next stream, so none of them takes the drop away again at once.
pub fn leave_for_drops(state: &mut EngineState) {
    state.idle.pick = None;
    state.idle.manual_pick = false;
    state.idle.left = state.points_settings.before_drops.iter().cloned().collect();
    state.idle.last_ahead_check = None;
}

/// Why the watched channel is watched, for the page.
pub fn watch_reason(state: &EngineState) -> WatchReason {
    if state.stopped || state.session.is_none() {
        return WatchReason::None;
    }
    let settings = &state.points_settings;
    let watch = state.watch.as_ref();
    if let Some(watch) = watch.filter(|w| w.mode == WatchMode::Points) {
        let login = watch.channel.login.to_lowercase();
        return if state.idle.pick.as_ref().is_some_and(|pick| pick.login == login) {
            WatchReason::ByHand
        } else if settings.points_first {
            WatchReason::PointsFirst
        } else if settings.before_drops.contains(&login) && !state.idle.left.contains(&login) {
            WatchReason::BeforeDrops
        } else {
            WatchReason::Idle
        };
    }
    // Until the first check has answered, nobody knows whether a channel is live.
    // One whose stream just ended is known not to be.
    let checked = state.idle.last_ahead_check.is_some() || !state.idle.behind_until.is_empty();
    if !settings.points_first {
        WatchReason::None
    } else if watch.is_some_and(|w| state.manual_channel.as_ref() == Some(&w.channel.id)) {
        WatchReason::DropByHand
    } else if !checked {
        WatchReason::None
    } else if waits_for_a_channel(state) {
        WatchReason::Waiting
    } else {
        WatchReason::Gap
    }
}
