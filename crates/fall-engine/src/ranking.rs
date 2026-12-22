//! The campaign ranking. Pure.

use std::cmp::Ordering;

use chrono::{DateTime, Utc};
use fall_model::{Campaign, PriorityMode, Settings};

use crate::consts::SCAN_WINDOW;
use crate::rules;

/// Index of the exact, case-sensitive game name in `priority`, else `priority.len() + 1`.
pub fn priority_rank(priority: &[String], game_name: &str) -> usize {
    priority.iter().position(|name| name == game_name).unwrap_or(priority.len() + 1)
}

/// 1-based place in `priority` for the queue view, 0 when absent.
pub fn queue_priority_rank(priority: &[String], game_name: &str) -> i64 {
    priority.iter().position(|name| name == game_name).map_or(0, |index| index as i64 + 1)
}

/// IDs of campaigns with a game name that can earn now, are eligible, not excluded, and (with
/// `priority_only`) in `priority`, stably sorted by priority rank, then (low availability) a
/// tightest slack before none and smaller slack first, then `ends_at`, then ID.
pub fn ranked_campaigns(campaigns: &[Campaign], settings: &Settings, now: DateTime<Utc>) -> Vec<String> {
    let mut kept: Vec<&Campaign> = campaigns
        .iter()
        .filter(|c| !c.game.name.is_empty() && rules::can_earn(c, now))
        .filter(|c| rules::eligible(c, settings.enable_badges_emotes))
        .filter(|c| !settings.exclude.contains(&c.game.name))
        .filter(|c| !settings.priority_only || settings.priority.contains(&c.game.name))
        .collect();
    kept.sort_by(|a, b| compare(a, b, settings, now));
    kept.into_iter().map(|c| c.id.clone()).collect()
}

fn compare(a: &Campaign, b: &Campaign, settings: &Settings, now: DateTime<Utc>) -> Ordering {
    let by_rank = priority_rank(&settings.priority, &a.game.name).cmp(&priority_rank(&settings.priority, &b.game.name));
    let by_slack = || match settings.priority_mode {
        // A campaign with nothing left to earn has no slack, so it ranks after one with a
        // reward at risk.
        PriorityMode::LowAvailability => match (rules::tightest_slack(a, now), rules::tightest_slack(b, now)) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
        PriorityMode::EndingSoonest => Ordering::Equal,
    };
    by_rank.then_with(by_slack).then_with(|| a.ends_at.cmp(&b.ends_at)).then_with(|| a.id.cmp(&b.id))
}

/// The ranked IDs whose campaign can progress within `SCAN_WINDOW`.
pub fn campaigns_within(campaigns: &[Campaign], ranked: &[String], now: DateTime<Utc>) -> Vec<String> {
    ranked
        .iter()
        .filter(|id| {
            campaigns.iter().find(|c| &c.id == *id).is_some_and(|c| rules::can_progress_within(c, now, SCAN_WINDOW))
        })
        .cloned()
        .collect()
}
