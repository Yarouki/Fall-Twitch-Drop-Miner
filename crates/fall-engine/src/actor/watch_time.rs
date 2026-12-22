//! Counting the watch time of each beat and handing it to the store.

use fall_model::LogLevel;
use fall_model::dto::WatchMode;
use tokio::time::Instant;

use super::{Actor, store_call};
use crate::consts::WATCH_TIME_WRITE_INTERVAL;

impl Actor {
    /// Counts a successful beat on `channel_id` for the campaign's game while a drop is mined,
    /// else for the game the channel plays. A beat on a channel left meanwhile counts nothing.
    pub(super) fn count_watch_time(&mut self, channel_id: &str) {
        let Some(watch) = self.state.watch.as_ref().filter(|w| w.channel.id == channel_id) else { return };
        let mined = self.state.campaign_id.as_ref().filter(|_| watch.mode == WatchMode::Drops);
        let campaign = mined.and_then(|id| self.state.inventory.iter().find(|c| &c.id == id));
        let game = campaign.map_or(&watch.channel.game, |c| &c.game);
        self.watch_tally.beat(channel_id, &game.name, self.deps.clock.now(), self.deps.clock.as_ref());
    }

    /// The tick's part: writes the collected time when the last write is a minute old.
    pub(super) async fn store_due_watch_time(&mut self) {
        if self.watch_time_stored.elapsed() >= WATCH_TIME_WRITE_INTERVAL {
            self.store_watch_time().await;
        }
    }

    /// Writes the collected time. What the store refuses is kept for the next write, and only
    /// the first failure in a row is logged. A write that ran into its time limit may still have
    /// landed, so a database that hangs can count up to a minute twice; losing it is no better.
    pub(super) async fn store_watch_time(&mut self) {
        self.watch_time_stored = Instant::now();
        let mut rows = self.watch_tally.take().into_iter();
        while let Some(row) = rows.next() {
            let written = store_call(self.deps.store.add_watch_time(row.day, &row.game, row.seconds)).await;
            if let Err(error) = written {
                self.watch_tally.put_back(std::iter::once(row).chain(rows));
                if !std::mem::replace(&mut self.watch_time_failing, true) {
                    self.log(LogLevel::Warning, format!("could not store the watch time, trying again: {error}"));
                }
                return;
            }
            self.watch_time_failing = false;
        }
    }
}
