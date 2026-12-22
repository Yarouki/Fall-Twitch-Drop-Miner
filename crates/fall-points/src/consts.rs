//! Numbers of the points rules. Declared once.

use std::time::Duration;

/// Twitch's smallest bet.
pub const MIN_BET_POINTS: i64 = 10;
/// VALUE strategy: fewest voters to consider a prediction.
pub const VALUE_MIN_VOTERS: i64 = 10;
/// VALUE strategy: smallest payout per point, stake included.
pub const VALUE_MIN_PAYOUT: f64 = 1.3;
/// VALUE strategy: smallest expected value.
pub const VALUE_MIN_EDGE: f64 = 0.10;
/// VALUE strategy: share of the Kelly stake to bet.
pub const VALUE_KELLY_SHARE: f64 = 0.25;
/// A bet fires at least this long before the lock.
pub const MIN_BET_LEAD: Duration = Duration::from_secs(3);
/// Twitch's longest prediction window. A larger value from the wire is clamped to it before
/// any date arithmetic, so a broken event cannot push the bet out of range.
pub const MAX_PREDICTION_WINDOW_SECONDS: i64 = 1_800;
/// Shortest delay when the window is already too short.
pub const MIN_BET_DELAY: Duration = Duration::from_millis(500);
/// ChannelPointsContext poll period on the watched channel.
pub const CHEST_POLL_INTERVAL: Duration = Duration::from_secs(180);
/// A `Pending` bet older than this becomes `Unknown`.
pub const STALE_PENDING_AFTER: Duration = Duration::from_secs(24 * 3600);
/// How often the stale sweep runs.
pub const EXPIRE_SWEEP_INTERVAL: Duration = Duration::from_secs(3600);
/// Bets kept in the history.
pub const PREDICTION_HISTORY_MAX: usize = 500;
/// Balance history points kept per channel.
pub const BALANCE_HISTORY_MAX: usize = 1_000;
/// While idle-watching, how often the channels above the watched one are checked, and how
/// often an empty idle list walk is retried.
pub const IDLE_RECHECK_INTERVAL: Duration = Duration::from_secs(180);
/// A `CLAIM` points event and the claim answer for the same chest arrive within this window
/// of each other, in either order.
pub const CHEST_EVENT_WINDOW: Duration = Duration::from_secs(60);
