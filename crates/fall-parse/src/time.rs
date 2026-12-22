//! Twitch timestamps.

use chrono::{DateTime, Utc};
use fall_model::time::zero_time;
use fall_model::{FallError, Result};

/// Parses an RFC 3339 time to UTC. An empty string is the zero time. Accepts up to nine
/// fractional digits, which Twitch sends in prediction times. Anything else is
/// `FallError::Decode`, which fails the whole inventory.
pub fn parse_time(text: &str) -> Result<DateTime<Utc>> {
    if text.is_empty() {
        return Ok(zero_time());
    }
    DateTime::parse_from_rfc3339(text)
        .map(|at| at.with_timezone(&Utc))
        .map_err(|err| FallError::Decode(format!("time {text:?} is not RFC 3339 ({err})")))
}

/// Like [`parse_time`] but `None` for empty or unparsable text, for optional fields such as
/// a prediction's `created_at`.
pub fn parse_time_opt(text: &str) -> Option<DateTime<Utc>> {
    if text.is_empty() {
        return None;
    }
    parse_time(text).ok()
}
