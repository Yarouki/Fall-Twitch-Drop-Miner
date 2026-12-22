//! Claim bookkeeping.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{DateTime, Utc};
use fall_model::campaign::REWARD_SEPARATOR;
use fall_model::store::ClaimRecord;
use fall_model::{Campaign, Drop as TwitchDrop};

use crate::rules;

/// Drop IDs claimed or being claimed. Shared between the actor and its claim jobs so two
/// paths never claim one drop twice. This lock is engine-internal; the Tauri layer never
/// sees it.
#[derive(Debug, Default)]
pub struct ClaimLedger {
    ids: Mutex<HashSet<String>>,
}

impl ClaimLedger {
    // A panic while the set was held cannot leave it half-written (every change is one
    // insert or remove), so a poisoned lock is still safe to read.
    fn lock(&self) -> MutexGuard<'_, HashSet<String>> {
        self.ids.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Reserves `drop_id`; `None` when it is already reserved or claimed. The reservation
    /// lasts while the guard lives: dropping it without [`ClaimGuard::commit`] releases it,
    /// so a job aborted by stop or sign-out never leaves a drop reserved forever.
    pub fn try_reserve(self: &Arc<Self>, drop_id: &str) -> Option<ClaimGuard> {
        // An empty ID reserves nothing and lets the claim go ahead.
        if !drop_id.is_empty() && !self.lock().insert(drop_id.to_owned()) {
            return None;
        }
        Some(ClaimGuard { ledger: Arc::clone(self), drop_id: drop_id.to_owned(), committed: false })
    }

    /// Releases a reservation. Called by [`ClaimGuard`]'s Drop.
    pub fn release(&self, drop_id: &str) {
        self.lock().remove(drop_id);
    }

    /// True when the drop was claimed or reserved.
    pub fn contains(&self, drop_id: &str) -> bool {
        self.lock().contains(drop_id)
    }

    /// Every reserved or claimed ID.
    pub fn snapshot(&self) -> HashSet<String> {
        self.lock().clone()
    }

    /// Forgets everything (sign-in, reload, stop).
    pub fn clear(&self) {
        self.lock().clear();
    }

    /// Marks a drop Twitch granted on its own as claimed for good.
    fn mark(&self, drop_id: &str) -> bool {
        drop_id.is_empty() || self.lock().insert(drop_id.to_owned())
    }
}

/// A live reservation of one drop ID.
#[derive(Debug)]
pub struct ClaimGuard {
    ledger: Arc<ClaimLedger>,
    drop_id: String,
    committed: bool,
}

impl ClaimGuard {
    /// The claim succeeded: keep the ID in the ledger.
    pub fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for ClaimGuard {
    fn drop(&mut self) {
        if !self.committed && !self.drop_id.is_empty() {
            self.ledger.release(&self.drop_id);
        }
    }
}

/// Drops of the fresh inventory that `drop_can_claim`, as `(drop_id, claim_id)`.
pub fn claimable(campaigns: &[Campaign], now: DateTime<Utc>) -> Vec<(String, String)> {
    campaigns
        .iter()
        .flat_map(|c| c.drops.iter())
        .filter(|drop| rules::drop_can_claim(drop, now))
        .map(|drop| (drop.id.clone(), drop.claim_id.clone()))
        .collect()
}

/// The picture of the first of the named rewards that `images`, reward name to image address,
/// has one for.
pub fn reward_image<'a>(mut names: impl Iterator<Item = &'a str>, images: &HashMap<String, String>) -> Option<&String> {
    names.find_map(|name| images.get(name.trim()).filter(|url| !url.is_empty()))
}

fn record(campaign: &Campaign, drop: &TwitchDrop, images: &HashMap<String, String>, now: DateTime<Utc>) -> ClaimRecord {
    let rewards: Vec<&str> = drop.benefits.iter().map(|b| b.name.as_str()).collect();
    let own = drop.benefits.iter().map(|b| &b.image_url).find(|url| !url.is_empty());
    let image_url = own.or_else(|| reward_image(rewards.iter().copied(), images)).cloned().unwrap_or_default();
    ClaimRecord {
        drop_id: drop.id.clone(),
        drop_name: drop.name.clone(),
        campaign_id: campaign.id.clone(),
        game: campaign.game.name.clone(),
        rewards: rewards.join(REWARD_SEPARATOR),
        claimed_at: now,
        image_url,
    }
}

/// The claim record for a drop: rewards joined with `", "`, `claimed_at = now`, and the picture
/// of its first reward that has one, else the one `images` (reward name to image address) has.
/// `None` when the drop is unknown.
pub fn claim_record(
    campaigns: &[Campaign],
    drop_id: &str,
    images: &HashMap<String, String>,
    now: DateTime<Utc>,
) -> Option<ClaimRecord> {
    let find = |c: &Campaign| c.drops.iter().find(|drop| drop.id == drop_id).map(|drop| record(c, drop, images, now));
    campaigns.iter().find_map(find)
}

/// Drops seen unclaimed in `baseline` and claimed now, not in `ledger`: Twitch granted them.
/// Updates `baseline`; a drop seen for the first time is only recorded. `images` as in
/// [`claim_record`].
pub fn granted_since(
    baseline: &mut HashMap<String, bool>,
    campaigns: &[Campaign],
    images: &HashMap<String, String>,
    ledger: &ClaimLedger,
    now: DateTime<Utc>,
) -> Vec<ClaimRecord> {
    let mut state = HashMap::with_capacity(baseline.len());
    let mut granted = Vec::new();
    for campaign in campaigns {
        for drop in &campaign.drops {
            state.insert(drop.id.clone(), drop.claimed);
            let was_unclaimed = baseline.get(&drop.id) == Some(&false);
            if was_unclaimed && drop.claimed && ledger.mark(&drop.id) {
                granted.push(record(campaign, drop, images, now));
            }
        }
    }
    *baseline = state;
    granted
}

fn mark_claimed(drop: &mut TwitchDrop) {
    drop.claimed = true;
    drop.current_minutes = drop.required_minutes;
    drop.overrun_beats = 0;
}

/// Marks every drop whose ID is in `claimed` as claimed with full minutes and no overrun.
pub fn reconcile(campaigns: &mut [Campaign], claimed: &HashSet<String>) {
    campaigns.iter_mut().flat_map(|c| c.drops.iter_mut()).filter(|d| claimed.contains(&d.id)).for_each(mark_claimed);
}

/// After a websocket claim: mark the drop claimed in the inventory. When it was the active
/// drop, keep the campaign with its next earnable drop, else move to the first ranked
/// campaign with an earnable drop, else none. Returns `(campaign_id, drop_id, log line)`.
pub fn after_claim(
    campaigns: &mut [Campaign],
    ranked: &[String],
    current_campaign: Option<&str>,
    active_drop: Option<&str>,
    claimed_drop: &str,
    now: DateTime<Utc>,
) -> (Option<String>, Option<String>, Option<String>) {
    let unchanged = (current_campaign.map(str::to_owned), active_drop.map(str::to_owned), None);
    let Some(drop) = campaigns.iter_mut().flat_map(|c| c.drops.iter_mut()).find(|d| d.id == claimed_drop) else {
        return unchanged;
    };
    mark_claimed(drop);
    if active_drop != Some(claimed_drop) {
        return unchanged;
    }
    let Some(finished) = current_campaign else { return (None, None, None) };
    let Some(held) = campaigns.iter().find(|c| c.id == finished) else {
        return (Some(finished.to_owned()), None, None);
    };
    if let Some(next) = rules::earnable_drop(held, now) {
        return (Some(finished.to_owned()), Some(next.id.clone()), None);
    }
    for id in ranked.iter().filter(|id| id.as_str() != finished) {
        let Some(campaign) = campaigns.iter().find(|c| &c.id == id) else { continue };
        if let Some(next) = rules::earnable_drop(campaign, now) {
            let log = format!("the claim finished {finished}, moving to {} ({})", campaign.name, campaign.game.name);
            return (Some(campaign.id.clone()), Some(next.id.clone()), Some(log));
        }
    }
    (None, None, None)
}
