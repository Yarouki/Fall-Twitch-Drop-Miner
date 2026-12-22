//! The inventory as one list.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use fall_model::campaign::{STATUS_ACTIVE, STATUS_EXPIRED, STATUS_UPCOMING};
use fall_model::{Campaign, Inventory, Result};
use serde_json::{Map, Value};

use crate::campaign::parse_campaign;
use crate::merge::merge_maps;
use crate::time::parse_time_opt;
use crate::value::{object_at, objects, text};

const IN_PROGRESS_PATH: [&str; 2] = ["currentUser", "inventory"];
const DASHBOARD_PATH: [&str; 1] = ["currentUser"];
const DETAIL_PATH: [&str; 2] = ["user", "dropCampaign"];

/// What `gameEventDrops` says about rewards already received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaimedBenefits {
    /// Reward name to image address, when both are non-empty.
    pub images: HashMap<String, String>,
    /// Benefit ID to `lastAwardedAt`, when it parses as RFC 3339.
    pub awarded: HashMap<String, DateTime<Utc>>,
}

/// Reads `currentUser.inventory.gameEventDrops` of the Inventory answer.
pub fn claimed_benefits(inventory: &Value) -> ClaimedBenefits {
    let mut claimed = ClaimedBenefits::default();
    for reward in list_at(inventory, &IN_PROGRESS_PATH, "gameEventDrops") {
        let (name, image) = (text(reward, "name"), text(reward, "imageURL"));
        // A reward held but never awarded says nothing about a drop, yet its image is
        // still the one its claim row shows.
        if !name.is_empty() && !image.is_empty() {
            claimed.images.insert(name, image);
        }
        if let Some(at) = parse_time_opt(&text(reward, "lastAwardedAt")) {
            claimed.awarded.insert(text(reward, "id"), at);
        }
    }
    claimed
}

/// Campaign IDs to ask `DropCampaignDetails` for, deduplicated, in order: every
/// `dropCampaignsInProgress[].id`, then every dashboard campaign with status `ACTIVE` or
/// `UPCOMING`.
pub fn detail_campaign_ids(inventory: &Value, dashboard: &Value) -> Vec<String> {
    let mut seen = HashSet::new();
    list_at(inventory, &IN_PROGRESS_PATH, "dropCampaignsInProgress")
        .chain(dashboard_campaigns(dashboard))
        .filter_map(|campaign| campaign.get("id").and_then(Value::as_str))
        .filter(|id| !id.is_empty() && seen.insert(*id))
        .map(str::to_owned)
        .collect()
}

/// Merges the Inventory answer, the ViewerDropsDashboard answer and the detail answers (in
/// batch order), parses every campaign that has a `game` object, and sorts: active at `now`
/// first, then `ends_at`, then `id`. `skipped_details` is left at 0 for the caller to set.
pub fn parse_inventory(
    inventory: &Value,
    dashboard: &Value,
    details: &[Value],
    now: DateTime<Utc>,
) -> Result<Inventory> {
    let claimed = claimed_benefits(inventory);
    let mut merged = MergedCampaigns::default();

    // The inventory copy carries the progress, so it is kept whatever its status says and
    // its lists win the merge.
    for campaign in list_at(inventory, &IN_PROGRESS_PATH, "dropCampaignsInProgress") {
        if let (Some(id), Some(fields)) = (campaign.get("id").and_then(Value::as_str), campaign.as_object()) {
            merged.replace(id, fields);
        }
    }
    for campaign in dashboard_campaigns(dashboard) {
        merged.merge(campaign);
    }
    for detail in details {
        if let Some(campaign) = object_at(detail, &DETAIL_PATH) {
            merged.merge(campaign);
        }
    }

    let mut campaigns = merged
        .order
        .into_iter()
        .filter(|campaign| campaign.get("game").is_some_and(Value::is_object))
        .map(|campaign| parse_campaign(&Value::Object(campaign), &claimed))
        .collect::<Result<Vec<_>>>()?;
    order_campaigns(&mut campaigns, now);

    Ok(Inventory { campaigns, reward_images: claimed.images, skipped_details: 0 })
}

/// Campaigns by ID in the order they were first seen.
#[derive(Default)]
struct MergedCampaigns {
    order: Vec<Map<String, Value>>,
    index: HashMap<String, usize>,
}

impl MergedCampaigns {
    fn replace(&mut self, id: &str, fields: &Map<String, Value>) {
        match self.index.get(id) {
            Some(&slot) => self.order[slot] = fields.clone(),
            None => self.push(id, fields.clone()),
        }
    }

    fn merge(&mut self, campaign: &Value) {
        let Some(fields) = campaign.as_object() else { return };
        let id = text(campaign, "id");
        match self.index.get(&id) {
            Some(&slot) => merge_maps(&mut self.order[slot], fields),
            None => self.push(&id, fields.clone()),
        }
    }

    fn push(&mut self, id: &str, fields: Map<String, Value>) {
        self.index.insert(id.to_owned(), self.order.len());
        self.order.push(fields);
    }
}

/// Dashboard campaigns whose status is `ACTIVE` or `UPCOMING`; ended ones are never earned.
fn dashboard_campaigns(dashboard: &Value) -> impl Iterator<Item = &Value> {
    list_at(dashboard, &DASHBOARD_PATH, "dropCampaigns").filter(|campaign| {
        let status = text(campaign, "status");
        status == STATUS_ACTIVE || status == STATUS_UPCOMING
    })
}

/// The object entries of the list at `key` inside the object at `path`.
fn list_at<'a>(data: &'a Value, path: &[&str], key: &str) -> impl Iterator<Item = &'a Value> {
    object_at(data, path).into_iter().flat_map(move |parent| objects(parent, key))
}

/// Running campaigns first, then the earliest end, then the ID. The ID makes the order total,
/// so the same inventory always lists its campaigns the same way.
fn order_campaigns(campaigns: &mut [Campaign], now: DateTime<Utc>) {
    let is_active =
        |campaign: &Campaign| campaign.status != STATUS_EXPIRED && now >= campaign.starts_at && now < campaign.ends_at;
    campaigns.sort_by(|left, right| {
        is_active(right)
            .cmp(&is_active(left))
            .then_with(|| left.ends_at.cmp(&right.ends_at))
            .then_with(|| left.id.cmp(&right.id))
    });
}
