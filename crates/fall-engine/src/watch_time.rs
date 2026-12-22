//! Counting how long each game was watched on each local day. Pure.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use fall_model::Clock;
use fall_model::store::WatchTime;

use crate::consts::WATCH_TIME_MAX_GAP;

/// The watch time the store does not have yet.
#[derive(Debug, Default)]
pub struct WatchTally {
    /// The channel of the last successful beat and the time its watching is counted up to.
    last: Option<(String, DateTime<Utc>)>,
    /// Seconds by local day and game.
    pending: BTreeMap<(NaiveDate, String), i64>,
}

impl WatchTally {
    /// A successful beat on `channel_id` at `now`: counts the time since the beat before it for
    /// `game`, at most [`WATCH_TIME_MAX_GAP`], and nothing for the first beat on a channel. Time
    /// across local midnight is split between the two days.
    pub fn beat(&mut self, channel_id: &str, game: &str, now: DateTime<Utc>, clock: &dyn Clock) {
        let counted_to = match &self.last {
            Some((channel, at)) if channel == channel_id => *at,
            _ => now,
        };
        // The upper bound is for a clock that was set back.
        let from = counted_to.clamp(now - WATCH_TIME_MAX_GAP, now);
        let seconds = (now - from).num_seconds();
        let (midnight, _) = clock.local_day(now);
        let before_midnight = (midnight - from).num_seconds().clamp(0, seconds);
        self.add(clock.local_date(from), game, before_midnight);
        self.add(clock.local_date(now), game, seconds - before_midnight);
        // Only whole seconds are counted; the rest of the last one goes to the next beat.
        self.last = Some((channel_id.to_owned(), from + Duration::seconds(seconds)));
    }

    /// Watching ended: the next beat is a first one, so the time until then is not counted.
    pub fn pause(&mut self) {
        self.last = None;
    }

    /// Hands out what was counted since the last call, for the store.
    pub fn take(&mut self) -> Vec<WatchTime> {
        let pending = std::mem::take(&mut self.pending);
        pending.into_iter().map(|((day, game), seconds)| WatchTime { day, game, seconds }).collect()
    }

    /// Takes back rows the store refused.
    pub fn put_back(&mut self, rows: impl IntoIterator<Item = WatchTime>) {
        for row in rows {
            self.add(row.day, &row.game, row.seconds);
        }
    }

    fn add(&mut self, day: NaiveDate, game: &str, seconds: i64) {
        if seconds > 0 {
            *self.pending.entry((day, game.to_owned())).or_default() += seconds;
        }
    }
}
