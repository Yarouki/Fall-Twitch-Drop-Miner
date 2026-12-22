//! Channel choice. Pure; no network.

use std::cmp::Reverse;
use std::collections::HashMap;

use chrono::{DateTime, Utc};
use fall_model::campaign::SPECIAL_GAME_IDS;
use fall_model::{Campaign, Channel, Settings};

use crate::consts::BUSIER_PERCENT;
use crate::ranking::priority_rank;
use crate::rules;

/// The campaign's allow list when it names at least one channel. An empty list counts as no
/// list.
pub fn allow_list(campaign: &Campaign) -> Option<&[Channel]> {
    campaign.allow_channels.as_deref().filter(|list| !list.is_empty())
}

/// False unless the campaign can earn now. Without an allow list: a special game earns on
/// any channel; else equal non-empty game IDs, else equal non-empty slugs. With an allow
/// list: the channel ID is in it.
pub fn channel_earns(channel: &Channel, campaign: &Campaign, now: DateTime<Utc>) -> bool {
    if !rules::can_earn(campaign, now) {
        return false;
    }
    match allow_list(campaign) {
        Some(list) => list.iter().any(|allowed| allowed.id == channel.id),
        None if SPECIAL_GAME_IDS.contains(&campaign.game.id.as_str()) => true,
        None if !channel.game.id.is_empty() && !campaign.game.id.is_empty() => channel.game.id == campaign.game.id,
        None => !channel.game.slug.is_empty() && channel.game.slug == campaign.game.slug,
    }
}

/// Ranked campaign IDs, reordered around the current campaign: a manual pick first; else
/// better-priority games, the current campaign, equal-rank others, lower ranks.
pub fn campaign_pick_order(
    campaigns: &[Campaign],
    ranked: &[String],
    current: Option<&str>,
    manual: Option<&str>,
    settings: &Settings,
) -> Vec<String> {
    let Some(held) = current.filter(|id| ranked.iter().any(|r| r == id)) else {
        return ranked.to_vec();
    };
    let others = || ranked.iter().filter(|id| id.as_str() != held);
    if manual == Some(held) {
        return std::iter::once(held.to_owned()).chain(others().cloned()).collect();
    }
    let rank_of = |id: &str| {
        let name = campaigns.iter().find(|c| c.id == id).map_or("", |c| c.game.name.as_str());
        priority_rank(&settings.priority, name)
    };
    let held_rank = rank_of(held);
    let better = others().filter(|id| rank_of(id) < held_rank);
    let equal = others().filter(|id| rank_of(id) == held_rank);
    let lower = others().filter(|id| rank_of(id) > held_rank);
    better.chain(std::iter::once(&held.to_owned())).chain(equal).chain(lower).cloned().collect()
}

/// The channel with the most viewers; the lower ID wins a tie, so a pick never depends on the
/// order of a map.
pub fn busiest<'a>(channels: impl Iterator<Item = &'a Channel>) -> Option<&'a Channel> {
    channels.max_by_key(|channel| (channel.viewers, Reverse(channel.id.as_str())))
}

/// `candidate` has at least [`BUSIER_PERCENT`] of the watched channel's viewers. More of them is
/// always required, so a channel without a viewer count never wins.
pub fn clearly_busier(candidate: &Channel, watched: &Channel) -> bool {
    candidate.viewers > watched.viewers
        && candidate.viewers.saturating_mul(100) >= watched.viewers.saturating_mul(BUSIER_PERCENT)
}

/// Strictly better priority rank of `candidate`'s game than `watched`'s.
pub fn channel_outranks(candidate: &Channel, watched: &Channel, priority: &[String]) -> bool {
    priority_rank(priority, &candidate.game.name) < priority_rank(priority, &watched.game.name)
}

/// True while the channel is inside its silence cooldown.
pub fn left_for_silence(silent_until: &HashMap<String, DateTime<Utc>>, channel_id: &str, now: DateTime<Utc>) -> bool {
    silent_until.get(channel_id).is_some_and(|until| now < *until)
}

/// A tracked channel and the campaign it earns, without a network call: for each campaign in
/// pick order with an earnable drop, the channel picked by hand (`by_hand`, its ID) or else the
/// busiest online tracked channel that earns it, preferring channels outside their silence
/// cooldown.
pub fn best_tracked_channel(
    campaigns: &[Campaign],
    pick_order: &[String],
    tracked: &[Channel],
    by_hand: Option<&str>,
    silent_until: &HashMap<String, DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<(Channel, String)> {
    for id in pick_order {
        let Some(campaign) = campaigns.iter().find(|c| &c.id == id) else { continue };
        if rules::earnable_drop(campaign, now).is_none() {
            continue;
        }
        let (silent, counting): (Vec<&Channel>, Vec<&Channel>) = tracked
            .iter()
            .filter(|ch| ch.online && channel_earns(ch, campaign, now))
            .partition(|ch| left_for_silence(silent_until, &ch.id, now));
        let picked = counting.iter().copied().find(|ch| Some(ch.id.as_str()) == by_hand);
        // A channel that may still count beats no channel at all.
        let best = picked.or_else(|| busiest(counting.into_iter())).or_else(|| busiest(silent.into_iter()));
        if let Some(channel) = best {
            return Some((channel.clone(), campaign.id.clone()));
        }
    }
    None
}

/// First channel not in cooldown, else the first channel.
pub fn pick_not_silent(
    channels: &[Channel],
    silent_until: &HashMap<String, DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<Channel> {
    channels.iter().find(|ch| !left_for_silence(silent_until, &ch.id, now)).or_else(|| channels.first()).cloned()
}

/// Online first, then viewers descending, then display name.
pub fn sort_for_view(channels: &mut [Channel]) {
    channels.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| b.viewers.cmp(&a.viewers))
            .then_with(|| a.display_name.cmp(&b.display_name))
            .then_with(|| a.id.cmp(&b.id))
    });
}
