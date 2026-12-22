//! DTOs of the mining commands.

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::campaign::{Campaign, Drop, Game};
use crate::channel::{Channel, ChannelFace};
use crate::log::LogEntry;
use crate::settings::Settings;

/// Engine state names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MinerState {
    #[default]
    LoggedOut,
    Idle,
    Fetching,
    Watching,
    Stopped,
    Error,
}

/// Why the ranking's top campaign is not the one mined. Empty when it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldReason {
    #[default]
    #[serde(rename = "")]
    None,
    Manual,
    NoChannel,
    SlackMargin,
    Deadline,
}

/// What the one watched channel is watched for. New in Fall; the UI may ignore it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchMode {
    /// Nothing is watched.
    #[default]
    None,
    /// A drop campaign is mined.
    Drops,
    /// A channel is watched for its channel points.
    Points,
}

/// Why a channel is watched for points, or why a drop is mined although points come first.
/// Empty while drops are mined as usual.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchReason {
    #[default]
    #[serde(rename = "")]
    None,
    /// Points: there is no drop to earn.
    Idle,
    /// Points: a person started this stream.
    ByHand,
    /// Points: the channel is marked to come before drops.
    BeforeDrops,
    /// Points: `points_first` is on.
    PointsFirst,
    /// `points_first` is on and no channel is live, so drops are mined meanwhile.
    Gap,
    /// `points_first` is on, no channel is live, and drops are off for that time.
    Waiting,
    /// `points_first` is on and a person sent Fall to a drop channel.
    DropByHand,
}

/// A drop that is lost unless Fall goes back to drops in time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DropAtRisk {
    pub drop: Drop,
    /// The last moment to start on it and still finish.
    pub switch_by: DateTime<Utc>,
}

/// `Status.campaign`: the campaign plus whether it can still finish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CampaignState {
    #[serde(flatten)]
    pub campaign: Campaign,
    pub finishable: bool,
}

/// A channel's game reduced to what the UI reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ChannelGameView {
    pub name: String,
    pub slug: String,
}

/// A tracked channel as listed in `Status.channels`. At most one has `watching: true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelView {
    pub id: String,
    pub login: String,
    pub display_name: String,
    pub game: ChannelGameView,
    pub viewers: i64,
    pub online: bool,
    pub acl: bool,
    pub watching: bool,
}

/// One game of the queue, in ranked order, with the campaign that comes next for it: the mined
/// one while the game is mined, else its best ranked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QueueEntry {
    pub id: String,
    pub name: String,
    /// Game display name.
    pub game: String,
    pub game_slug: String,
    pub box_art_url: String,
    /// How many ranked campaigns the game has, this one included.
    pub campaigns: i64,
    pub ends_at: DateTime<Utc>,
    pub remaining_minutes: i64,
    /// Tightest slack at the last refresh, truncated to whole minutes; `None` when nothing
    /// is left to earn.
    pub slack_minutes: Option<i64>,
    /// 1-based place in `settings.priority`, 0 when not listed.
    pub priority_rank: i64,
    pub mining: bool,
    pub manual: bool,
}

/// `get_status`: what the miner does right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub state: MinerState,
    pub detail: String,
    pub login: String,
    pub user_id: String,
    /// The one watched channel.
    pub channel: Option<Channel>,
    pub campaign: Option<CampaignState>,
    pub drop: Option<Drop>,
    pub queue: Vec<QueueEntry>,
    pub queue_total: i64,
    pub hold_reason: HoldReason,
    pub stopped: bool,
    pub running: bool,
    pub signed_in: bool,
    pub claimed_total: i64,
    pub claimed_today: i64,
    pub last_heartbeat: DateTime<Utc>,
    pub last_refresh: DateTime<Utc>,
    pub last_error: String,
    pub settings: Settings,
    /// Tracked channels: online first, then viewers descending, then display name.
    pub channels: Vec<ChannelView>,
    /// Drops, points or none.
    pub watch_mode: WatchMode,
    pub watch_reason: WatchReason,
    /// The setting of the same name, for the switch on the first page.
    pub points_first: bool,
    /// The drop that runs out of time first while points come before it.
    pub drop_at_risk: Option<DropAtRisk>,
}

/// One campaign as the inventory page reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CampaignView {
    pub id: String,
    pub name: String,
    pub game: Game,
    pub status: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub linked: bool,
    pub link_url: String,
    pub has_badge_or_emote: bool,
    pub drops: Vec<Drop>,
    /// Display name, else login, empty names dropped.
    pub allowed_channels: Vec<String>,
    pub claimed_drops: i64,
    pub total_drops: i64,
    pub remaining_minutes: i64,
    /// Mean drop progress, 0 to 1.
    pub progress: f64,
    pub active: bool,
    pub upcoming: bool,
    pub excluded: bool,
    /// The game is on the priority list, matched as the ranking matches it.
    pub priority: bool,
    pub finishable: bool,
    pub active_drop: Option<Drop>,
    /// Only set when `active_drop` is `None`.
    pub next_drop: Option<Drop>,
}

/// `get_campaigns`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CampaignsResponse {
    pub campaigns: Vec<CampaignView>,
    pub updated_at: DateTime<Utc>,
}

/// One game of the inventory with its list membership.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameView {
    #[serde(flatten)]
    pub game: Game,
    pub priority: bool,
    pub excluded: bool,
}

/// `get_games`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GamesResponse {
    pub games: Vec<GameView>,
    pub settings: Settings,
}

/// `search_games`: Twitch categories matching the search, in Twitch's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameSearchResponse {
    pub games: Vec<Game>,
}

/// `get_channel_faces`: name and picture of the channels Twitch knows, in no order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelFacesResponse {
    pub channels: Vec<ChannelFace>,
}

/// One claimed drop as the dashboard reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaimView {
    pub drop_id: String,
    pub drop_name: String,
    pub campaign_id: String,
    pub game: String,
    pub game_slug: String,
    pub rewards: String,
    pub claimed_at: DateTime<Utc>,
    pub image_url: String,
}

/// `get_claims`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaimsResponse {
    pub claims: Vec<ClaimView>,
}

/// `get_logs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogsResponse {
    pub entries: Vec<LogEntry>,
}

/// `get_sign_in`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignInInfo {
    pub signed_in: bool,
    /// When the token was stored; `None` when signed out.
    pub updated_at: Option<DateTime<Utc>>,
    /// Twitch refused the stored token: Fall is signed out until the next sign-in.
    pub token_rejected: bool,
}

/// Success answer of action commands. A failure is `Err(String)` with the sentence the UI shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ActionResult {
    pub ok: bool,
}

impl ActionResult {
    pub const OK: Self = Self { ok: true };
}

/// Success answer of `twitch_sign_out`. Fall forgets the token either way; `revoked` says
/// whether Twitch confirmed that the token no longer works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SignOutResult {
    pub ok: bool,
    pub revoked: bool,
}

/// Success answer of `twitch_sign_in`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignInResult {
    pub ok: bool,
    pub login: String,
    pub user_id: String,
}

/// Answer of `miner_start` (`"running"`) and `miner_stop` (`"stopped"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MinerStateResult {
    pub state: &'static str,
}
