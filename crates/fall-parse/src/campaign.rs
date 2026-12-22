//! Campaigns and drops.

use chrono::{DateTime, Utc};
use fall_model::campaign::{BENEFIT_BADGE, BENEFIT_EMOTE};
use fall_model::{Benefit, Campaign, Channel, Drop, FallError, Result};
use serde_json::Value;

use crate::game::parse_game;
use crate::inventory::ClaimedBenefits;
use crate::time::parse_time;
use crate::value::{flag, int_of, objects, text};

/// Reads one merged campaign object. Drops are sorted by `required_minutes`, then `id`.
/// `has_badge_or_emote` is true when any benefit is `BADGE` or `EMOTE`.
pub fn parse_campaign(object: &Value, claimed: &ClaimedBenefits) -> Result<Campaign> {
    let id = text(object, "id");
    let owner = format!("campaign {id}");
    let game = parse_game(&object["game"]);
    let starts_at = time_field(object, "startAt", &owner)?;
    let ends_at = time_field(object, "endAt", &owner)?;

    let mut drops = objects(object, "timeBasedDrops")
        .map(|drop| parse_drop(drop, &id, &game.name, claimed))
        .collect::<Result<Vec<_>>>()?;
    drops
        .sort_by(|left, right| left.required_minutes.cmp(&right.required_minutes).then_with(|| left.id.cmp(&right.id)));

    let has_badge_or_emote = drops
        .iter()
        .flat_map(|drop| &drop.benefits)
        .any(|benefit| benefit.kind == BENEFIT_BADGE || benefit.kind == BENEFIT_EMOTE);

    Ok(Campaign {
        name: text(object, "name"),
        status: text(object, "status"),
        starts_at,
        ends_at,
        linked: object.get("self").is_some_and(|edge| flag(edge, "isAccountConnected")),
        link_url: text(object, "accountLinkURL"),
        description: text(object, "description").trim().to_owned(),
        details_url: text(object, "detailsURL"),
        allow_channels: parse_allow_channels(object),
        has_badge_or_emote,
        drops,
        game,
        id,
    })
}

/// Reads one `timeBasedDrops` entry. Without a `self` edge the drop counts as claimed when
/// every benefit was awarded inside `[starts_at, ends_at)` and there is at least one benefit;
/// a claimed drop has `current_minutes = required_minutes`.
pub fn parse_drop(object: &Value, campaign_id: &str, game_name: &str, claimed: &ClaimedBenefits) -> Result<Drop> {
    let id = text(object, "id");
    let owner = format!("drop {id}");
    let mut drop = Drop {
        name: text(object, "name"),
        campaign_id: campaign_id.to_owned(),
        game: game_name.to_owned(),
        starts_at: time_field(object, "startAt", &owner)?,
        ends_at: time_field(object, "endAt", &owner)?,
        required_minutes: int_of(&object["requiredMinutesWatched"]),
        benefits: parse_benefits(object),
        precondition_ids: objects(object, "preconditionDrops")
            .filter_map(|precondition| precondition.get("id").and_then(Value::as_str))
            .map(str::to_owned)
            .collect(),
        id,
        ..Drop::default()
    };

    match object.get("self").filter(|edge| edge.is_object()) {
        Some(edge) => {
            drop.claim_id = text(edge, "dropInstanceID");
            drop.claimed = flag(edge, "isClaimed");
            drop.current_minutes = int_of(&edge["currentMinutesWatched"]);
        }
        // Without a self edge, a reward granted while the drop ran is the only sign of a claim.
        None => drop.claimed = awarded_within(&drop, claimed),
    }
    if drop.claimed {
        drop.current_minutes = drop.required_minutes;
    }
    Ok(drop)
}

/// True when the drop has a benefit and every benefit was awarded in `[starts_at, ends_at)`.
fn awarded_within(drop: &Drop, claimed: &ClaimedBenefits) -> bool {
    !drop.benefits.is_empty()
        && drop.benefits.iter().all(|benefit| {
            claimed.awarded.get(&benefit.id).is_some_and(|at| *at >= drop.starts_at && *at < drop.ends_at)
        })
}

fn parse_benefits(drop: &Value) -> Vec<Benefit> {
    objects(drop, "benefitEdges")
        .filter_map(|edge| edge.get("benefit").filter(|benefit| benefit.is_object()))
        .map(|benefit| Benefit {
            id: text(benefit, "id"),
            name: text(benefit, "name"),
            kind: text(benefit, "distributionType"),
            image_url: text(benefit, "imageAssetURL"),
        })
        .collect()
}

/// Parses a time field and names its owner in the error, so a log line says which campaign
/// broke the inventory.
fn time_field(object: &Value, key: &str, owner: &str) -> Result<DateTime<Utc>> {
    parse_time(&text(object, key)).map_err(|err| match err {
        FallError::Decode(reason) => FallError::Decode(format!("{owner} {key}: {reason}")),
        other => other,
    })
}

/// Reads `allow`. `None` when missing or `isEnabled` is false. Login is `name`, else `login`
/// (empty skipped); display name is `displayName`, else the login; `acl = true`.
pub fn parse_allow_channels(campaign: &Value) -> Option<Vec<Channel>> {
    let allow = campaign.get("allow").filter(|allow| allow.is_object())?;
    if allow.get("isEnabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    // The details answer names a channel `displayName` and `name`, the inventory answer
    // `name` and `url`; reading one spelling left the other kind blank.
    let channels: Vec<Channel> = objects(allow, "channels")
        .filter_map(|entry| {
            let login = [text(entry, "name"), text(entry, "login")].into_iter().find(|login| !login.is_empty())?;
            let display = text(entry, "displayName");
            let display_name = if display.is_empty() { login.clone() } else { display };
            Some(Channel { id: text(entry, "id"), login, display_name, acl: true, ..Channel::default() })
        })
        .collect();
    // An empty list means "no allow list", which the model spells as None.
    (!channels.is_empty()).then_some(channels)
}
