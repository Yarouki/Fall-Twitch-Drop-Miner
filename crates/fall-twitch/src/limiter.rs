//! A spacing limiter, not a token bucket.

use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::consts::GQL_RATE_PER_SECOND;

/// Each [`SpacingLimiter::wait`] reserves the slot `max(now, next)`, sets
/// `next = slot + interval`, then sleeps until the slot. One limiter per request class.
#[derive(Debug)]
pub struct SpacingLimiter {
    interval: Duration,
    next: Mutex<Instant>,
}

impl SpacingLimiter {
    /// A limiter for `per_second` calls per second.
    pub fn per_second(per_second: u32) -> Self {
        // A zero rate would leave no gap between calls at all, so it means the GQL rate.
        let per_second = if per_second == 0 { GQL_RATE_PER_SECOND } else { per_second };
        Self { interval: Duration::from_secs(1) / per_second, next: Mutex::new(Instant::now()) }
    }

    /// Waits for this caller's slot. Dropping the future gives the slot up silently.
    pub async fn wait(&self) {
        let slot = {
            let mut next = self.next.lock().await;
            let slot = (*next).max(Instant::now());
            *next = slot + self.interval;
            slot
        };
        tokio::time::sleep_until(slot).await;
    }
}
