//! [`LogHub`]: the sink every `Logger` writes to.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use fall_model::{Clock, LogEntry, LogLevel, LogSink};
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;

use crate::buffer::{BUFFER_CAPACITY, LogBuffer, SUBSCRIBE_BACKLOG, SUBSCRIBER_QUEUE};
use crate::file::FileSink;

/// Subscriber ID returned by [`LogHub::subscribe`].
pub type SubscriptionId = u64;

/// Lines queued for the file writer; a full queue drops the line (a stalled disk must not
/// grow memory or block a writer).
pub const FILE_QUEUE: usize = 1_024;

/// Live subscribers kept at most. A page that reloads without unsubscribing would otherwise
/// add one subscriber per visit forever, so a new subscriber pushes out the oldest.
pub const MAX_SUBSCRIBERS: usize = 8;

/// Longest message kept, in characters. A longer one is cut on a character and ends in
/// "...", so one runaway answer cannot fill the buffer or the file.
pub const MESSAGE_MAX_CHARS: usize = 2_000;
const CUT_MARK: &str = "...";

/// Name of the thread that writes the log file.
const FILE_THREAD: &str = "fall-log-file";
/// How often [`LogHub::flush`] looks at the writer's progress.
const FLUSH_POLL: Duration = Duration::from_millis(10);

/// Buffer, subscribers and the file. `write` holds the lock only to push and fan out with
/// `try_send`; the file is written by a background thread fed through a bounded channel.
pub struct LogHub {
    inner: Mutex<HubInner>,
    clock: Arc<dyn Clock>,
}

struct HubInner {
    buffer: LogBuffer,
    subscribers: Vec<Subscriber>,
    next_subscription: SubscriptionId,
    file: Option<FileQueue>,
}

/// The file writer's queue, the threshold its sink applies, how many lines a full queue
/// dropped since the last line got through, and how many lines were queued and written.
struct FileQueue {
    sender: mpsc::Sender<LogEntry>,
    threshold: LogLevel,
    dropped: u64,
    queued: u64,
    /// Counted up by the writer thread after each line.
    written: Arc<AtomicU64>,
}

impl FileQueue {
    /// Queues one entry. Lines the file would skip never take a slot. After a drop, the
    /// first line that fits again is preceded by one line saying how many were lost.
    /// Returns false when the writer is gone.
    fn send(&mut self, entry: LogEntry) -> bool {
        if entry.level > self.threshold {
            return !self.sender.is_closed();
        }
        if self.dropped > 0 {
            let marker = LogEntry {
                id: entry.id,
                time: entry.time,
                level: LogLevel::Warning,
                message: dropped_text(self.dropped),
            };
            match self.sender.try_send(marker) {
                Ok(()) => {
                    self.dropped = 0;
                    self.queued += 1;
                }
                Err(TrySendError::Full(_)) => {
                    self.dropped += 1;
                    return true;
                }
                Err(TrySendError::Closed(_)) => return false,
            }
        }
        match self.sender.try_send(entry) {
            Ok(()) => {
                self.queued += 1;
                true
            }
            Err(TrySendError::Full(_)) => {
                self.dropped += 1;
                true
            }
            Err(TrySendError::Closed(_)) => false,
        }
    }
}

fn dropped_text(count: u64) -> String {
    if count == 1 { "1 log line was dropped".to_owned() } else { format!("{count} log lines were dropped") }
}

/// `message`, cut to [`MESSAGE_MAX_CHARS`] characters with [`CUT_MARK`] at the end.
fn capped(message: String) -> String {
    if message.chars().count() <= MESSAGE_MAX_CHARS {
        return message;
    }
    let mut cut: String = message.chars().take(MESSAGE_MAX_CHARS - CUT_MARK.chars().count()).collect();
    cut.push_str(CUT_MARK);
    cut
}

struct Subscriber {
    id: SubscriptionId,
    /// Live entries with an ID at or below this were asked to be skipped.
    after: i64,
    sender: mpsc::Sender<LogEntry>,
}

impl LogHub {
    /// A hub with the default capacity and no file.
    pub fn new(clock: Arc<dyn Clock>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(HubInner {
                buffer: LogBuffer::new(BUFFER_CAPACITY),
                subscribers: Vec::new(),
                next_subscription: 1,
                file: None,
            }),
            clock,
        })
    }

    /// Starts the file writer on a thread of its own. File writes block, and a plain thread
    /// keeps them off the async runtime without holding one of its blocking slots. Attaching
    /// again replaces the previous writer, which ends when its queue closes. Lines already in
    /// the buffer, such as boot lines logged before the file was ready, are written first.
    pub fn attach_file(&self, mut sink: FileSink) {
        let threshold = sink.threshold();
        let (sender, mut queue) = mpsc::channel::<LogEntry>(FILE_QUEUE);
        let written = Arc::new(AtomicU64::new(0));
        let progress = Arc::clone(&written);
        let spawned = std::thread::Builder::new().name(FILE_THREAD.into()).spawn(move || {
            while let Some(entry) = queue.blocking_recv() {
                sink.write(&entry);
                progress.fetch_add(1, Ordering::Release);
            }
        });
        match spawned {
            Ok(_) => self.set_file_counted(sender, threshold, written),
            Err(error) => eprintln!("Fall could not start its log file writer: {error}"),
        }
    }

    /// Waits until the writer thread has written every line queued so far, at most `limit`.
    /// Exit calls it before the process ends, so the last lines reach the file. False when
    /// the limit passed first.
    pub async fn flush(&self, limit: Duration) -> bool {
        let Some((target, written)) = self.lock().file.as_ref().map(|file| (file.queued, Arc::clone(&file.written)))
        else {
            return true;
        };
        let deadline = tokio::time::Instant::now() + limit;
        while written.load(Ordering::Acquire) < target {
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(FLUSH_POLL).await;
        }
        true
    }

    /// Entries with `id > after`, the newest `limit` (`get_logs`).
    pub fn entries(&self, after: i64, limit: usize) -> Vec<LogEntry> {
        self.lock().buffer.entries(after, limit)
    }

    /// Up to `SUBSCRIBE_BACKLOG` entries after `after`, then live entries with a larger ID.
    /// With [`MAX_SUBSCRIBERS`] already live, the oldest is dropped and its stream ends.
    pub fn subscribe(&self, after: i64) -> (SubscriptionId, Vec<LogEntry>, mpsc::Receiver<LogEntry>) {
        let mut inner = self.lock();
        // Backlog and registration happen under one lock, so no entry falls between them.
        let backlog = inner.buffer.entries(after, SUBSCRIBE_BACKLOG);
        let (sender, receiver) = mpsc::channel(SUBSCRIBER_QUEUE);
        let id = inner.next_subscription;
        inner.next_subscription += 1;
        // Subscribers are pushed in order, so the front is the oldest.
        let excess = (inner.subscribers.len() + 1).saturating_sub(MAX_SUBSCRIBERS);
        inner.subscribers.drain(..excess);
        inner.subscribers.push(Subscriber { id, after, sender });
        (id, backlog, receiver)
    }

    /// Drops a subscriber (also done when its channel is closed).
    pub fn unsubscribe(&self, id: SubscriptionId) {
        self.lock().subscribers.retain(|subscriber| subscriber.id != id);
    }

    /// Ends every stream. For a window that is taken down: its page has no chance to unsubscribe,
    /// and a send to a page that is gone does not fail.
    pub fn unsubscribe_all(&self) {
        self.lock().subscribers.clear();
    }

    /// Live subscribers; a closed one is counted until the next write notices it.
    pub fn subscriber_count(&self) -> usize {
        self.lock().subscribers.len()
    }

    fn set_file_counted(&self, sender: mpsc::Sender<LogEntry>, threshold: LogLevel, written: Arc<AtomicU64>) {
        let mut inner = self.lock();
        let mut file = FileQueue { sender, threshold, dropped: 0, queued: 0, written };
        for entry in inner.buffer.entries(0, 0) {
            if !file.send(entry) {
                break;
            }
        }
        inner.file = Some(file);
    }

    fn lock(&self) -> MutexGuard<'_, HubInner> {
        // A panic while the lock was held leaves the buffer consistent: every mutation is a
        // single push or retain. Logging must keep working, so poisoning is ignored.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl LogSink for LogHub {
    fn write(&self, level: LogLevel, message: String) {
        let mut inner = self.lock();
        // The clock is read under the lock, so a larger ID never carries an earlier time.
        let entry = inner.buffer.push(self.clock.now(), level, capped(message));

        inner.subscribers.retain(|subscriber| {
            if entry.id <= subscriber.after {
                return !subscriber.sender.is_closed();
            }
            !matches!(subscriber.sender.try_send(entry.clone()), Err(TrySendError::Closed(_)))
        });

        let file_closed = inner.file.as_mut().is_some_and(|file| !file.send(entry));
        if file_closed {
            inner.file = None;
        }
    }
}
