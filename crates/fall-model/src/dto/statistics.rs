//! Statistics DTOs: watch time and claimed drops by local day and by game.

use chrono::NaiveDate;
use serde::Serialize;

/// One local day of the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayStatistics {
    pub day: NaiveDate,
    /// Whole minutes watched.
    pub minutes: i64,
    /// Drops claimed.
    pub drops: i64,
}

/// One game over the whole window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameStatistics {
    /// Game display name.
    pub game: String,
    /// Empty when the game is not in the inventory.
    pub game_slug: String,
    /// Empty when the game is not in the inventory.
    pub box_art_url: String,
    pub minutes: i64,
    pub drops: i64,
}

/// `get_statistics`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Statistics {
    /// The first local day with watch time, inside the window or before it. `None` until Fall
    /// has watched something.
    pub since: Option<NaiveDate>,
    /// Every local day of the window, oldest first, today last.
    pub days: Vec<DayStatistics>,
    /// Most minutes first, then most drops, then name.
    pub games: Vec<GameStatistics>,
}
