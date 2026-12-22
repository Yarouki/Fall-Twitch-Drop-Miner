//! Model predicates. Pure functions over campaigns and drops.
//!
//! Drops are looked up inside their campaign, so preconditions resolve by ID within the same
//! campaign. Precondition recursion has a cycle guard.

use chrono::{DateTime, Duration, Utc};
use fall_model::campaign::STATUS_EXPIRED;
use fall_model::{Campaign, Drop};

use crate::consts::{CLAIM_WINDOW, MAX_OVERRUN_BEATS};

/// `Claimed`, or no minutes to watch with an ID.
pub fn drop_done(drop: &Drop) -> bool {
    drop.claimed || (drop.required_minutes <= 0 && !drop.id.is_empty())
}

/// `max(required - current, 0)`.
pub fn drop_remaining(drop: &Drop) -> i64 {
    (drop.required_minutes - drop.current_minutes).max(0)
}

/// Not claimed, required > 0, overrun below `MAX_OVERRUN_BEATS`.
pub fn drop_earnable(drop: &Drop) -> bool {
    !drop.claimed && drop.required_minutes > 0 && drop.overrun_beats < MAX_OVERRUN_BEATS
}

/// Has a claim ID, not claimed, minutes full, and `now < ends_at + 24 h`.
pub fn drop_can_claim(drop: &Drop, now: DateTime<Utc>) -> bool {
    !drop.claim_id.is_empty()
        && !drop.claimed
        && drop.current_minutes >= drop.required_minutes
        && now < drop.ends_at + CLAIM_WINDOW
}

/// 0 when current or required <= 0, 1 when claimed with required > 0, else
/// `min(current / required, 1)`.
pub fn drop_progress(drop: &Drop) -> f64 {
    if drop.claimed && drop.required_minutes > 0 {
        return 1.0;
    }
    if drop.current_minutes <= 0 || drop.required_minutes <= 0 {
        return 0.0;
    }
    if drop.current_minutes >= drop.required_minutes {
        return 1.0;
    }
    drop.current_minutes as f64 / drop.required_minutes as f64
}

/// Not `EXPIRED` and `starts_at <= now < ends_at`.
pub fn campaign_active(campaign: &Campaign, now: DateTime<Utc>) -> bool {
    campaign.status != STATUS_EXPIRED && campaign.starts_at <= now && now < campaign.ends_at
}

/// Not `EXPIRED` and `now < starts_at`.
pub fn campaign_upcoming(campaign: &Campaign, now: DateTime<Utc>) -> bool {
    campaign.status != STATUS_EXPIRED && now < campaign.starts_at
}

fn find_drop<'a>(campaign: &'a Campaign, id: &str) -> Option<&'a Drop> {
    campaign.drops.iter().find(|drop| drop.id == id)
}

/// Remaining minutes of `drop` plus, recursively, of each existing unfinished precondition.
pub fn total_remaining(campaign: &Campaign, drop: &Drop) -> i64 {
    chain_remaining(campaign, drop, &mut Vec::new())
}

// `path` holds the drops on the current recursion path; a precondition already on it is a
// cycle and adds nothing, because following it would never end.
fn chain_remaining<'a>(campaign: &'a Campaign, drop: &'a Drop, path: &mut Vec<&'a str>) -> i64 {
    path.push(&drop.id);
    let mut total = drop_remaining(drop);
    for id in &drop.precondition_ids {
        if path.contains(&id.as_str()) {
            continue;
        }
        if let Some(pre) = find_drop(campaign, id).filter(|pre| !drop_done(pre)) {
            total += chain_remaining(campaign, pre, path);
        }
    }
    path.pop();
    total
}

/// `(drop.ends_at - now) - total_remaining` minutes.
pub fn slack(campaign: &Campaign, drop: &Drop, now: DateTime<Utc>) -> Duration {
    (drop.ends_at - now) - Duration::minutes(total_remaining(campaign, drop))
}

/// Smallest slack over drops that are not done and not ended; `None` when there are none.
pub fn tightest_slack(campaign: &Campaign, now: DateTime<Utc>) -> Option<Duration> {
    campaign
        .drops
        .iter()
        .filter(|drop| !drop_done(drop) && now < drop.ends_at)
        .map(|drop| slack(campaign, drop, now))
        .min()
}

/// Done, or not ended with slack >= 0 and every existing precondition finishable.
pub fn drop_finishable(campaign: &Campaign, drop: &Drop, now: DateTime<Utc>) -> bool {
    chain_finishable(campaign, drop, now, &mut Vec::new())
}

fn chain_finishable<'a>(campaign: &'a Campaign, drop: &'a Drop, now: DateTime<Utc>, path: &mut Vec<&'a str>) -> bool {
    if drop_done(drop) {
        return true;
    }
    if now >= drop.ends_at || slack(campaign, drop, now) < Duration::zero() {
        return false;
    }
    path.push(&drop.id);
    let preconditions_ok = drop.precondition_ids.iter().all(|id| {
        path.contains(&id.as_str())
            || find_drop(campaign, id).is_none_or(|pre| chain_finishable(campaign, pre, now, path))
    });
    path.pop();
    preconditions_ok
}

/// Some unfinished drop is finishable, or no drop is left.
pub fn campaign_finishable(campaign: &Campaign, now: DateTime<Utc>) -> bool {
    let mut left = campaign.drops.iter().filter(|drop| !drop_done(drop)).peekable();
    if left.peek().is_none() {
        return true;
    }
    left.any(|drop| drop_finishable(campaign, drop, now))
}

/// Every precondition ID exists and is claimed (an unknown ID is unmet).
pub fn preconditions_met(campaign: &Campaign, drop: &Drop) -> bool {
    drop.precondition_ids.iter().all(|id| find_drop(campaign, id).is_some_and(|pre| pre.claimed))
}

/// Among earnable drops with preconditions met, started, not ended and finishable, the one
/// with the fewest remaining minutes; the first in drop order wins a tie.
pub fn earnable_drop(campaign: &Campaign, now: DateTime<Utc>) -> Option<&Drop> {
    let mut best: Option<&Drop> = None;
    for drop in &campaign.drops {
        let candidate = drop_earnable(drop)
            && preconditions_met(campaign, drop)
            && drop.starts_at <= now
            && now < drop.ends_at
            && drop_finishable(campaign, drop, now);
        if !candidate {
            continue;
        }
        if best.is_some_and(|b| drop_remaining(drop) >= drop_remaining(b)) {
            continue;
        }
        best = Some(drop);
    }
    best
}

/// Active and has an earnable drop.
pub fn can_earn(campaign: &Campaign, now: DateTime<Utc>) -> bool {
    campaign_active(campaign, now) && earnable_drop(campaign, now).is_some()
}

/// Badge or emote campaigns need the setting; the rest need a linked account.
pub fn eligible(campaign: &Campaign, allow_badges_emotes: bool) -> bool {
    if campaign.has_badge_or_emote { allow_badges_emotes } else { campaign.linked }
}

/// Not `EXPIRED`, not ended, starts before `now + window`, and some unclaimed drop with
/// `now < ends_at` starts before `now + window`.
pub fn can_progress_within(campaign: &Campaign, now: DateTime<Utc>, window: Duration) -> bool {
    let deadline = now + window;
    if campaign.status == STATUS_EXPIRED || now >= campaign.ends_at || campaign.starts_at >= deadline {
        return false;
    }
    campaign.drops.iter().any(|drop| !drop.claimed && now < drop.ends_at && drop.starts_at < deadline)
}

/// The cheapest unfinished drop's `total_remaining`, 0 when none.
pub fn campaign_remaining(campaign: &Campaign) -> i64 {
    campaign.drops.iter().filter(|drop| !drop_done(drop)).map(|drop| total_remaining(campaign, drop)).min().unwrap_or(0)
}

/// Count of done drops.
pub fn claimed_drops(campaign: &Campaign) -> i64 {
    campaign.drops.iter().filter(|drop| drop_done(drop)).count() as i64
}

/// Mean drop progress, 0 with no drops.
pub fn campaign_progress(campaign: &Campaign) -> f64 {
    if campaign.drops.is_empty() {
        return 0.0;
    }
    campaign.drops.iter().map(drop_progress).sum::<f64>() / campaign.drops.len() as f64
}

/// Only meaningful without an active drop: the done drop with the latest `ends_at`, else the
/// first drop, else `None`.
pub fn next_drop(campaign: &Campaign, _now: DateTime<Utc>) -> Option<&Drop> {
    let mut best: Option<&Drop> = None;
    for drop in campaign.drops.iter().filter(|drop| drop_done(drop)) {
        if best.is_none_or(|b| drop.ends_at > b.ends_at) {
            best = Some(drop);
        }
    }
    best.or_else(|| campaign.drops.first())
}
