//! Bonus chest timing.

use chrono::{DateTime, Utc};

use crate::consts::CHEST_POLL_INTERVAL;

/// When the watched channel's ChannelPointsContext is polled: right after a channel starts
/// being watched, then every `CHEST_POLL_INTERVAL`, and right after `claim-available`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChestPoller {
    pub channel_id: Option<String>,
    pub last_poll: Option<DateTime<Utc>>,
    pub in_flight: bool,
    /// The chest claim last sent. The user topic and the poll can both report one chest, and
    /// a second claim would only fail.
    pub last_claim_id: Option<String>,
}

impl ChestPoller {
    /// The watched channel changed (or became `None`); the next poll is due at once.
    pub fn watch(&mut self, channel_id: Option<String>) {
        // A poll still running for the old channel no longer blocks the new one; its answer
        // is matched by channel ID when it arrives. The last claim ID stays: a claim sent
        // before a switch away and back may still be in flight.
        self.channel_id = channel_id;
        self.last_poll = None;
        self.in_flight = false;
    }

    /// True when a poll should start now.
    pub fn due(&self, now: DateTime<Utc>) -> bool {
        if self.channel_id.is_none() {
            return false;
        }
        let Some(last_poll) = self.last_poll else {
            return true;
        };
        // A clock set back makes the age negative; polling at once beats waiting for the clock
        // to catch up.
        let Ok(since) = (now - last_poll).to_std() else {
            return true;
        };
        // Measured from the start of the last poll, so a poll in flight blocks the next one for
        // one interval. One that has not answered by then is lost (its job ended without a
        // result) and stops blocking; network calls time out long before that.
        since >= CHEST_POLL_INTERVAL
    }

    /// A poll started.
    pub fn started(&mut self, now: DateTime<Utc>) {
        self.in_flight = true;
        self.last_poll = Some(now);
    }

    /// A poll ended, successful or not.
    pub fn finished(&mut self) {
        self.in_flight = false;
    }
}
