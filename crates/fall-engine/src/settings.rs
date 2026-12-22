//! Validating and merging settings patches. Pure. A refused value is
//! `FallError::InvalidSetting` with a sentence naming the field and its range; nothing is
//! stored then.

use std::collections::HashSet;

use fall_model::channel::normalize_login;
use fall_model::settings::{
    BET_DELAY_SECONDS_RANGE, BET_MAX_POINTS_RANGE, BET_MINIMUM_POINTS_RANGE, BET_PERCENTAGE_GAP_RANGE,
    BET_PERCENTAGE_RANGE, GAME_LIST_MAX, GAME_NAME_MAX_LEN, IDLE_CHANNELS_MAX,
};
use fall_model::{
    BetStrategy, FallError, PointsSettings, PointsSettingsPatch, PriorityMode, Result, Settings, SettingsPatch,
};

fn invalid(text: impl Into<String>) -> FallError {
    FallError::InvalidSetting(text.into())
}

fn in_range<T: PartialOrd + Copy>(value: i64, (low, high): (T, T), convert: fn(i64) -> Option<T>) -> Option<T> {
    convert(value).filter(|v| *v >= low && *v <= high)
}

/// Merges a mining patch into `current`. `priority_mode` must be `ending_soonest` or
/// `low_availability`; `priority` and `exclude` are cleaned with [`clean_names`] and capped by
/// [`GAME_LIST_MAX`] and [`GAME_NAME_MAX_LEN`]. A game cannot end up in both lists: the list
/// the patch names wins and the game leaves the other; both lists naming it is an error.
pub fn apply_patch(current: &Settings, patch: SettingsPatch) -> Result<Settings> {
    let mut next = current.clone();
    if let Some(mode) = patch.priority_mode {
        next.priority_mode = match mode.as_str() {
            "ending_soonest" => PriorityMode::EndingSoonest,
            "low_availability" => PriorityMode::LowAvailability,
            _ => return Err(invalid("The priority mode must be ending_soonest or low_availability.")),
        };
    }
    if let Some(value) = patch.priority_only {
        next.priority_only = value;
    }
    if let Some(value) = patch.enable_badges_emotes {
        next.enable_badges_emotes = value;
    }
    let priority = patch.priority.map(|names| game_list("priority", names)).transpose()?;
    let exclude = patch.exclude.map(|names| game_list("exclude", names)).transpose()?;
    merge_lists(&mut next, priority, exclude)?;
    Ok(next)
}

fn merge_lists(next: &mut Settings, priority: Option<Vec<String>>, exclude: Option<Vec<String>>) -> Result<()> {
    if let (Some(priority), Some(exclude)) = (&priority, &exclude)
        && let Some(game) = priority.iter().find(|name| exclude.contains(name))
    {
        return Err(invalid(format!("{game} cannot be in the priority list and the exclude list at once.")));
    }
    if let Some(priority) = priority {
        next.exclude.retain(|name| !priority.contains(name));
        next.priority = priority;
    }
    if let Some(exclude) = exclude {
        next.priority.retain(|name| !exclude.contains(name));
        next.exclude = exclude;
    }
    Ok(())
}

/// A cleaned game list within the caps; the error names the list.
fn game_list(list: &str, names: Vec<String>) -> Result<Vec<String>> {
    let names = clean_names(names);
    if names.len() > GAME_LIST_MAX {
        return Err(invalid(format!("The {list} list holds at most {GAME_LIST_MAX} games.")));
    }
    if names.iter().any(|name| name.chars().count() > GAME_NAME_MAX_LEN) {
        return Err(invalid(format!("A game name in the {list} list is longer than {GAME_NAME_MAX_LEN} characters.")));
    }
    Ok(names)
}

/// Trims, drops empty and duplicate names, keeps order.
pub fn clean_names(names: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    names
        .into_iter()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && seen.insert(name.clone()))
        .collect()
}

/// Merges a points patch: ranges from `fall_model::settings`, strategy one of the five wire
/// names, idle logins lowercased and checked with [`normalize_login`], deduplicated, at most
/// `IDLE_CHANNELS_MAX`. Only channels on the idle list keep a mark in `before_drops`.
pub fn apply_points_patch(current: &PointsSettings, patch: PointsSettingsPatch) -> Result<PointsSettings> {
    let mut next = current.clone();
    if let Some(value) = patch.claim_chests {
        next.claim_chests = value;
    }
    if let Some(value) = patch.make_predictions {
        next.make_predictions = value;
    }
    if let Some(name) = patch.bet_strategy {
        next.bet_strategy = parse_strategy(&name)?;
    }
    let as_u32 = |v: i64| u32::try_from(v).ok();
    if let Some(value) = patch.bet_percentage {
        next.bet_percentage = in_range(value, BET_PERCENTAGE_RANGE, as_u32)
            .ok_or_else(|| range_error("bet percentage", BET_PERCENTAGE_RANGE))?;
    }
    if let Some(value) = patch.bet_max_points {
        next.bet_max_points =
            in_range(value, BET_MAX_POINTS_RANGE, Some).ok_or_else(|| range_error("bet cap", BET_MAX_POINTS_RANGE))?;
    }
    if let Some(value) = patch.bet_minimum_points {
        next.bet_minimum_points = in_range(value, BET_MINIMUM_POINTS_RANGE, Some)
            .ok_or_else(|| range_error("minimum balance for a bet", BET_MINIMUM_POINTS_RANGE))?;
    }
    if let Some(value) = patch.bet_percentage_gap {
        next.bet_percentage_gap = in_range(value, BET_PERCENTAGE_GAP_RANGE, as_u32)
            .ok_or_else(|| range_error("vote gap", BET_PERCENTAGE_GAP_RANGE))?;
    }
    if let Some(value) = patch.bet_delay_seconds {
        next.bet_delay_seconds = in_range(value, BET_DELAY_SECONDS_RANGE, as_u32)
            .ok_or_else(|| range_error("bet delay in seconds", BET_DELAY_SECONDS_RANGE))?;
    }
    if let Some(list) = patch.idle_channels {
        next.idle_channels = clean_idle_list(list)?;
    }
    if let Some(value) = patch.points_first {
        next.points_first = value;
    }
    if let Some(value) = patch.drops_while_offline {
        next.drops_while_offline = value;
    }
    if let Some(list) = patch.before_drops {
        next.before_drops = clean_idle_list(list)?;
    }
    // A mark belongs to its place on the list and goes with it.
    next.before_drops.retain(|login| next.idle_channels.contains(login));
    Ok(next)
}

fn range_error<T: std::fmt::Display>(field: &str, (low, high): (T, T)) -> FallError {
    invalid(format!("The {field} must be from {low} to {high}."))
}

fn parse_strategy(name: &str) -> Result<BetStrategy> {
    match name {
        "VALUE" => Ok(BetStrategy::Value),
        "SMART" => Ok(BetStrategy::Smart),
        "PERCENTAGE" => Ok(BetStrategy::Percentage),
        "HIGH_ODDS" => Ok(BetStrategy::HighOdds),
        "MOST_VOTED" => Ok(BetStrategy::MostVoted),
        _ => Err(invalid("The bet strategy must be VALUE, SMART, PERCENTAGE, HIGH_ODDS or MOST_VOTED.")),
    }
}

fn clean_idle_list(list: Vec<String>) -> Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for text in list.iter().filter(|text| !text.trim().is_empty()) {
        let login =
            normalize_login(text).ok_or_else(|| invalid(format!("{} is not a Twitch channel name.", text.trim())))?;
        if seen.insert(login.clone()) {
            out.push(login);
        }
    }
    if out.len() > IDLE_CHANNELS_MAX {
        return Err(invalid(format!("The idle list holds at most {IDLE_CHANNELS_MAX} channels.")));
    }
    Ok(out)
}
