//! Settings for mining and channel points.
//!
//! Defaults and bounds are declared here once. Validation is behaviour and lives in
//! `fall-engine::settings`; storage lives in `fall-store`.

use serde::{Deserialize, Serialize};

/// Bounds of `bet_percentage` (percent of the balance per bet).
pub const BET_PERCENTAGE_RANGE: (u32, u32) = (1, 100);
/// Bounds of `bet_max_points`. Twitch's smallest bet is 10 points.
pub const BET_MAX_POINTS_RANGE: (i64, i64) = (10, 1_000_000);
/// Bounds of `bet_minimum_points` (skip betting below this balance).
pub const BET_MINIMUM_POINTS_RANGE: (i64, i64) = (0, 10_000_000);
/// Bounds of `bet_percentage_gap` (SMART vote-share gap in percentage points).
pub const BET_PERCENTAGE_GAP_RANGE: (u32, u32) = (0, 100);
/// Bounds of `bet_delay_seconds` (seconds before the lock).
pub const BET_DELAY_SECONDS_RANGE: (u32, u32) = (5, 120);
/// Most games the priority list and the exclude list each keep.
pub const GAME_LIST_MAX: usize = 200;
/// Longest game name either list accepts, in characters.
pub const GAME_NAME_MAX_LEN: usize = 100;
/// Most logins the idle list keeps.
pub const IDLE_CHANNELS_MAX: usize = 50;
/// Longest Twitch login.
pub const LOGIN_MAX_LEN: usize = 25;

/// How the ranking orders campaigns of equal priority.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityMode {
    EndingSoonest,
    #[default]
    LowAvailability,
}

/// Mining settings. Serialized exactly as the UI's `Settings` type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub priority_mode: PriorityMode,
    /// Rank only games in `priority`.
    pub priority_only: bool,
    /// Ordered game display names, case-sensitive.
    pub priority: Vec<String>,
    /// Game display names never mined.
    pub exclude: Vec<String>,
    pub enable_badges_emotes: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            priority_mode: PriorityMode::LowAvailability,
            priority_only: false,
            priority: Vec::new(),
            exclude: Vec::new(),
            enable_badges_emotes: false,
        }
    }
}

/// A partial update from `update_settings`: only present keys change.
///
/// The mode arrives as text, so an unknown one gets Fall's own sentence; only a wrong JSON type
/// gets a serde message. A `null` field and a key Fall does not know are ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SettingsPatch {
    pub priority_mode: Option<String>,
    pub priority_only: Option<bool>,
    pub priority: Option<Vec<String>>,
    pub exclude: Option<Vec<String>>,
    pub enable_badges_emotes: Option<bool>,
}

/// Prediction strategies. `fall_points::strategy` says how each one picks an outcome.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BetStrategy {
    Value,
    #[default]
    Smart,
    Percentage,
    HighOdds,
    MostVoted,
}

/// Channel points settings. Betting is off by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointsSettings {
    /// Claim bonus chests (user topic plus the ChannelPointsContext poll).
    pub claim_chests: bool,
    /// Lowercase logins, in priority order, watched when no campaign can be mined, and ahead of
    /// every drop while `points_first` is on.
    pub idle_channels: Vec<String>,
    /// Channel points come before drops: the idle channels are watched whenever one is live.
    pub points_first: bool,
    /// With `points_first`, whether drops are mined while none of the idle channels is live.
    pub drops_while_offline: bool,
    /// The idle channels that come before drops even without `points_first`. Always a part of
    /// `idle_channels`.
    pub before_drops: Vec<String>,
    /// Master switch for prediction betting.
    pub make_predictions: bool,
    pub bet_strategy: BetStrategy,
    pub bet_percentage: u32,
    pub bet_max_points: i64,
    pub bet_minimum_points: i64,
    pub bet_percentage_gap: u32,
    pub bet_delay_seconds: u32,
}

impl Default for PointsSettings {
    fn default() -> Self {
        Self {
            claim_chests: true,
            idle_channels: Vec::new(),
            points_first: false,
            drops_while_offline: true,
            before_drops: Vec::new(),
            make_predictions: false,
            bet_strategy: BetStrategy::Smart,
            bet_percentage: 5,
            bet_max_points: 5_000,
            bet_minimum_points: 1_000,
            bet_percentage_gap: 20,
            bet_delay_seconds: 30,
        }
    }
}

/// A partial update from `update_points_settings`. Numbers arrive as `i64`, so one out of
/// range gets Fall's own sentence.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PointsSettingsPatch {
    pub claim_chests: Option<bool>,
    pub idle_channels: Option<Vec<String>>,
    pub points_first: Option<bool>,
    pub drops_while_offline: Option<bool>,
    pub before_drops: Option<Vec<String>>,
    pub make_predictions: Option<bool>,
    pub bet_strategy: Option<String>,
    pub bet_percentage: Option<i64>,
    pub bet_max_points: Option<i64>,
    pub bet_minimum_points: Option<i64>,
    pub bet_percentage_gap: Option<i64>,
    pub bet_delay_seconds: Option<i64>,
}
