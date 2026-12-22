//! When a bet fires.

use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::consts::{MAX_PREDICTION_WINDOW_SECONDS, MIN_BET_DELAY, MIN_BET_LEAD};

/// With window `W`, creation `C`, setting `D`: missing W or C gives `D` from now; else
/// `max(W - (now - C) - max(D, 3 s), 0.5 s)`. Vectors: W=120 age 0 D=30 gives 90 s; W=120
/// age 30 D=30 gives 60 s; W=60 D=0 gives 57 s; W=20 D=30 gives 0.5 s; missing W and C with
/// D=25 give 25 s. The window counts at most `MAX_PREDICTION_WINDOW_SECONDS`, and the delay
/// is never longer than the window, even for a creation time in the future.
pub fn bet_delay(
    window_seconds: Option<i64>,
    created_at: Option<DateTime<Utc>>,
    delay_setting: u32,
    now: DateTime<Utc>,
) -> Duration {
    let fallback = Duration::from_secs(u64::from(delay_setting));
    let (Some(window), Some(created_at)) = (window_seconds.filter(|&window| window > 0), created_at) else {
        return fallback;
    };
    let window_ms = window.min(MAX_PREDICTION_WINDOW_SECONDS) * 1000;
    let lead = fallback.max(MIN_BET_LEAD);
    let lead_ms = i64::try_from(lead.as_millis()).unwrap_or(i64::MAX);
    let elapsed_ms = (now - created_at).num_milliseconds();
    let remaining_ms = window_ms.saturating_sub(elapsed_ms).saturating_sub(lead_ms).min(window_ms);
    // try_from fails only for a negative number, which is too short anyway.
    Duration::from_millis(u64::try_from(remaining_ms).unwrap_or(0)).max(MIN_BET_DELAY)
}
