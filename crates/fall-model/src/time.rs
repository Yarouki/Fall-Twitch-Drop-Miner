//! Time conventions shared by every crate.
//!
//! A time that never happened is `0001-01-01T00:00:00Z`, and the UI treats any year before
//! 2000 as unset. Domain types use plain `DateTime<Utc>` and compare against [`zero_time`];
//! chrono serializes it as exactly that string.

use chrono::{DateTime, Datelike, Utc};

/// Seconds from the Unix epoch to 0001-01-01T00:00:00Z.
const ZERO_TIME_SECONDS: i64 = -62_135_596_800;

/// The "never" time, `0001-01-01T00:00:00Z`.
pub fn zero_time() -> DateTime<Utc> {
    // The constant is a valid timestamp, so the fallback is never taken.
    DateTime::from_timestamp(ZERO_TIME_SECONDS, 0).unwrap_or(DateTime::<Utc>::MIN_UTC)
}

/// True for the zero time and anything before the year 2000, matching the UI's rule.
pub fn is_unset(at: DateTime<Utc>) -> bool {
    at.year() < 2000
}
