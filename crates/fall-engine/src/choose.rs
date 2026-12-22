//! Which campaign to mine and why a campaign is held. Pure.

use chrono::{DateTime, Utc};
use fall_model::dto::HoldReason;
use fall_model::{Campaign, Channel, PriorityMode, Settings};

use crate::channels::channel_earns;
use crate::consts::CAMPAIGN_SLACK_MARGIN;
use crate::ranking::priority_rank;
use crate::rules;

/// Inputs of a campaign pick.
#[derive(Debug, Clone, Copy)]
pub struct PickInput<'a> {
    pub campaigns: &'a [Campaign],
    pub ranked: &'a [String],
    pub settings: &'a Settings,
    pub current: Option<&'a str>,
    pub manual: Option<&'a str>,
    pub tracked: &'a [Channel],
    pub now: DateTime<Utc>,
}

/// The pick: campaign ID, its earnable drop ID, and the hold reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub campaign_id: Option<String>,
    pub drop_id: Option<String>,
    pub hold: HoldReason,
}

impl Pick {
    fn none() -> Self {
        Self { campaign_id: None, drop_id: None, hold: HoldReason::None }
    }

    fn of(campaign: &Campaign, now: DateTime<Utc>, hold: HoldReason) -> Self {
        Self {
            campaign_id: Some(campaign.id.clone()),
            drop_id: rules::earnable_drop(campaign, now).map(|drop| drop.id.clone()),
            hold,
        }
    }
}

fn ranked_earnable<'a>(
    campaigns: &'a [Campaign],
    ranked: &[String],
    id: &str,
    now: DateTime<Utc>,
) -> Option<&'a Campaign> {
    if !ranked.iter().any(|r| r == id) {
        return None;
    }
    campaigns.iter().find(|c| c.id == id).filter(|c| rules::earnable_drop(c, now).is_some())
}

/// The campaign to mine: the top earnable one. A manual pick wins while ranked and earnable;
/// otherwise keep the current campaign unless the top is playable on a tracked online channel
/// and outranks it by priority, slack margin (low availability) or deadline (ending soonest).
pub fn pick_campaign(input: PickInput<'_>) -> Pick {
    let PickInput { campaigns, ranked, settings, current, manual, tracked, now } = input;
    let Some(top) = ranked.iter().find_map(|id| ranked_earnable(campaigns, ranked, id, now)) else {
        return Pick::none();
    };
    if let Some(picked) = manual.and_then(|id| ranked_earnable(campaigns, ranked, id, now)) {
        return Pick::of(picked, now, manual_hold_reason(ranked, &picked.id));
    }
    let Some(held) = current.and_then(|id| ranked_earnable(campaigns, ranked, id, now)) else {
        return Pick::of(top, now, HoldReason::None);
    };
    if top.id == held.id {
        return Pick::of(top, now, HoldReason::None);
    }
    // A takeover must be watchable now: a campaign tighter only on paper, on a game nobody
    // streams, would cost the minutes already watched and mine nothing.
    if !tracked.iter().any(|ch| ch.online && channel_earns(ch, top, now)) {
        return Pick::of(held, now, HoldReason::NoChannel);
    }
    if priority_rank(&settings.priority, &top.game.name) < priority_rank(&settings.priority, &held.game.name) {
        return Pick::of(top, now, HoldReason::None);
    }
    match settings.priority_mode {
        PriorityMode::LowAvailability => match (rules::tightest_slack(top, now), rules::tightest_slack(held, now)) {
            (Some(top_slack), Some(held_slack)) if held_slack - top_slack >= CAMPAIGN_SLACK_MARGIN => {
                Pick::of(top, now, HoldReason::None)
            }
            _ => Pick::of(held, now, HoldReason::SlackMargin),
        },
        PriorityMode::EndingSoonest if top.ends_at < held.ends_at => Pick::of(top, now, HoldReason::None),
        PriorityMode::EndingSoonest => Pick::of(held, now, HoldReason::Deadline),
    }
}

/// Empty when the manual pick is `ranked[0]`, else `Manual`.
pub fn manual_hold_reason(ranked: &[String], manual_id: &str) -> HoldReason {
    match ranked.first() {
        Some(first) if first != manual_id => HoldReason::Manual,
        _ => HoldReason::None,
    }
}

/// True while the manual pick is still ranked and has an earnable drop; false clears it.
pub fn manual_selection_locked(campaigns: &[Campaign], ranked: &[String], manual_id: &str, now: DateTime<Utc>) -> bool {
    ranked_earnable(campaigns, ranked, manual_id, now).is_some()
}

/// Warning text for a held or manually picked campaign that cannot finish, once per
/// campaign until it is finishable again.
pub fn unfinishable_warning(campaign: &Campaign, manual: bool, now: DateTime<Utc>) -> Option<String> {
    if now >= campaign.ends_at || rules::campaign_finishable(campaign, now) {
        return None;
    }
    let (drop, needed) = campaign
        .drops
        .iter()
        .filter(|drop| !rules::drop_done(drop))
        .map(|drop| (drop, rules::total_remaining(campaign, drop)))
        .min_by_key(|(_, needed)| *needed)?;
    let left = (drop.ends_at - now).num_minutes().max(0);
    let reason = if manual { "the manual pick" } else { "the campaign being mined" };
    Some(format!(
        "{reason} cannot finish: {} ({}) needs {needed} minute(s) and the drop {} has {left} minute(s) left; \
         working on another campaign",
        campaign.name, campaign.game.name, drop.name
    ))
}
