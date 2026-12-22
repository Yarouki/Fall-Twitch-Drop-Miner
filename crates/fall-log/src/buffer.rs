//! The ring buffer the log page reads.

use std::collections::VecDeque;

use chrono::{DateTime, Utc};
use fall_model::{LogEntry, LogLevel};

/// Entries the buffer keeps.
pub const BUFFER_CAPACITY: usize = 1_000;
/// Backlog entries a new subscriber receives.
pub const SUBSCRIBE_BACKLOG: usize = 200;
/// Queue length of one subscriber; a full queue drops the entry.
pub const SUBSCRIBER_QUEUE: usize = 64;

/// Last [`BUFFER_CAPACITY`] entries with IDs from 1, strictly increasing.
#[derive(Debug)]
pub struct LogBuffer {
    entries: VecDeque<LogEntry>,
    next_id: i64,
    capacity: usize,
}

impl LogBuffer {
    pub fn new(capacity: usize) -> Self {
        Self { entries: VecDeque::with_capacity(capacity), next_id: 1, capacity }
    }

    /// Appends one entry, dropping the oldest when full, and returns it.
    pub fn push(&mut self, time: DateTime<Utc>, level: LogLevel, message: String) -> LogEntry {
        let entry = LogEntry { id: self.next_id, time, level, message };
        self.next_id += 1;
        self.entries.push_back(entry.clone());
        while self.entries.len() > self.capacity {
            self.entries.pop_front();
        }
        entry
    }

    /// Entries with `id > after`, oldest first; the newest `limit` when `limit > 0`.
    pub fn entries(&self, after: i64, limit: usize) -> Vec<LogEntry> {
        // IDs increase along the deque, so the entries after `after` form one tail.
        let first = self.entries.partition_point(|entry| entry.id <= after);
        let available = self.entries.len() - first;
        let skip = if limit > 0 { available.saturating_sub(limit) } else { 0 };
        self.entries.iter().skip(first + skip).cloned().collect()
    }
}
