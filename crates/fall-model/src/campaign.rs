//! Drop campaigns as the engine keeps them. Field names are the JSON names the UI reads;
//! fields the UI must not see are `#[serde(skip)]`.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::channel::Channel;
use crate::serde_util::none_as_empty_list;
use crate::time::zero_time;

/// Twitch campaign status that counts as running.
pub const STATUS_ACTIVE: &str = "ACTIVE";
/// Twitch campaign status for a campaign that has not started.
pub const STATUS_UPCOMING: &str = "UPCOMING";
/// Twitch campaign status for an ended campaign.
pub const STATUS_EXPIRED: &str = "EXPIRED";
/// Benefit distribution type of a badge.
pub const BENEFIT_BADGE: &str = "BADGE";
/// Benefit distribution type of an emote.
pub const BENEFIT_EMOTE: &str = "EMOTE";
/// Joins benefit names in a claim's `rewards` text.
pub const REWARD_SEPARATOR: &str = ", ";
/// Games whose campaigns are earned on any channel without an allow list.
pub const SPECIAL_GAME_IDS: [&str; 2] = ["509663", "509672"];

/// A Twitch game (category).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    /// The GraphQL `displayName`, never the inventory's own `game.name`.
    pub name: String,
    pub slug: String,
    /// Box art address without the `-WxH` size suffix.
    pub box_art_url: String,
}

/// One reward of a drop.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Benefit {
    pub id: String,
    pub name: String,
    /// Twitch's `distributionType`, for example `BADGE` or `EMOTE`.
    #[serde(rename = "type")]
    pub kind: String,
    pub image_url: String,
}

/// A time-based drop inside a campaign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drop {
    pub id: String,
    pub name: String,
    pub campaign_id: String,
    /// Game display name of the parent campaign.
    pub game: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub required_minutes: i64,
    pub current_minutes: i64,
    pub claimed: bool,
    pub benefits: Vec<Benefit>,
    /// `self.dropInstanceID`, the only claim ID ever used. Never built locally.
    #[serde(skip)]
    pub claim_id: String,
    /// IDs from `preconditionDrops`.
    pub precondition_ids: Vec<String>,
    /// Silent beats counted against this drop. Reset on every refresh.
    #[serde(skip)]
    pub overrun_beats: i64,
}

impl Default for Drop {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            campaign_id: String::new(),
            game: String::new(),
            starts_at: zero_time(),
            ends_at: zero_time(),
            required_minutes: 0,
            current_minutes: 0,
            claimed: false,
            benefits: Vec::new(),
            claim_id: String::new(),
            precondition_ids: Vec::new(),
            overrun_beats: 0,
        }
    }
}

/// A drop campaign merged from the inventory, the dashboard and the details query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Campaign {
    pub id: String,
    pub name: String,
    pub game: Game,
    /// Twitch's raw status (`ACTIVE`, `UPCOMING`, `EXPIRED`, ...).
    pub status: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// `self.isAccountConnected`.
    pub linked: bool,
    pub link_url: String,
    /// What the organiser wrote about the campaign, empty when nothing. Twitch has no text for a
    /// single reward.
    pub description: String,
    /// The organiser's page about the campaign, or empty.
    pub details_url: String,
    /// `None` when the campaign has no allow list (any channel of the game earns it).
    /// Serialized as `[]` then, because the UI never accepts a null array.
    #[serde(serialize_with = "none_as_empty_list", default)]
    pub allow_channels: Option<Vec<Channel>>,
    pub has_badge_or_emote: bool,
    /// Sorted by `required_minutes`, then `id`.
    pub drops: Vec<Drop>,
}

impl Default for Campaign {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            game: Game::default(),
            status: String::new(),
            starts_at: zero_time(),
            ends_at: zero_time(),
            linked: false,
            link_url: String::new(),
            description: String::new(),
            details_url: String::new(),
            allow_channels: None,
            has_badge_or_emote: false,
            drops: Vec::new(),
        }
    }
}

/// The result of one full inventory fetch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// In inventory order: active first, then `ends_at`, then `id`.
    pub campaigns: Vec<Campaign>,
    /// Reward name to image address, from `gameEventDrops`.
    pub reward_images: HashMap<String, String>,
    /// Detail operations Twitch refused.
    pub skipped_details: usize,
}

/// `DropCurrentSessionContext` answer: the drop Twitch counts on a channel right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentDrop {
    pub drop_id: String,
    pub current_minutes: i64,
}
