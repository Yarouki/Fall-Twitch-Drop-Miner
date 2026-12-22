//! The connection task: dials, runs one session at a time and waits between reconnects.

mod session;

use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

use fall_model::pubsub::ConnectionState;
use fall_model::{Logger, PubSubAuth, PubSubEvent, Topic};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::consts::{
    HANDSHAKE_TIMEOUT, PING_INTERVAL, PING_WRITE_TIMEOUT, PONG_TIMEOUT, PUBSUB_URL, RECONNECT_AT_ONCE_AFTER,
    RECONNECT_DOUBLE_BELOW, RECONNECT_FIRST_DELAY, RECONNECT_RESET_AFTER,
};
use crate::proxy::process_env;

/// Events waiting for the engine beyond this are dropped, so an engine that stopped reading
/// cannot grow this task's memory without bound.
const MAX_BACKLOG: usize = 1024;

/// Address, environment and timings of a connection. The app uses the constants and the
/// process's environment; a local server can stand in for Twitch.
#[derive(Debug, Clone)]
pub(crate) struct Options {
    pub url: String,
    /// Reads the variables that name a proxy.
    pub env: fn(&str) -> Option<String>,
    pub ping_interval: Duration,
    pub pong_timeout: Duration,
    pub write_timeout: Duration,
    pub handshake_timeout: Duration,
    pub first_delay: Duration,
    pub double_below: Duration,
    pub reset_after: Duration,
    pub at_once_after: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            url: PUBSUB_URL.to_owned(),
            env: process_env,
            ping_interval: PING_INTERVAL,
            pong_timeout: PONG_TIMEOUT,
            write_timeout: PING_WRITE_TIMEOUT,
            handshake_timeout: HANDSHAKE_TIMEOUT,
            first_delay: RECONNECT_FIRST_DELAY,
            double_below: RECONNECT_DOUBLE_BELOW,
            reset_after: RECONNECT_RESET_AFTER,
            at_once_after: RECONNECT_AT_ONCE_AFTER,
        }
    }
}

/// Runs until `cancel` fires: connect (through the proxy rule), send the topic diff, then
/// read frames, answer topic changes from `topics`, ping every 3 minutes and close when no
/// PONG arrives in 10 s. After any end of a connection, wait [`next_delay`] and dial again.
/// Logs `websocket connected` and `websocket closed: <err>, reconnect in <delay>`.
pub async fn run(
    auth: PubSubAuth,
    topics: watch::Receiver<BTreeSet<Topic>>,
    events: mpsc::Sender<PubSubEvent>,
    cancel: CancellationToken,
    log: Logger,
) {
    run_with(Options::default(), auth, topics, events, cancel, log).await;
}

pub(crate) async fn run_with(
    options: Options,
    auth: PubSubAuth,
    mut topics: watch::Receiver<BTreeSet<Topic>>,
    events: mpsc::Sender<PubSubEvent>,
    cancel: CancellationToken,
    log: Logger,
) {
    let mut delivery = Delivery::new(events, log.clone());
    let mut last_delay: Option<Duration> = None;
    loop {
        let end = session::serve(&options, &auth, &mut topics, &mut delivery, &cancel, &log).await;
        let lived = end.connected_at.map(|at| at.elapsed()).unwrap_or_default();
        let (reason, reconnect_now) = match end.kind {
            session::EndKind::Stopped => return,
            session::EndKind::Failed(reason) => (reason, false),
            session::EndKind::ReconnectAsked => {
                ("Twitch asked for a reconnect".to_owned(), lived >= options.at_once_after)
            }
        };
        if lived >= options.reset_after {
            last_delay = None;
        }
        let wait = if reconnect_now {
            Duration::ZERO
        } else {
            let wait = last_delay.map_or(options.first_delay, |previous| delay_after(previous, lived, &options));
            last_delay = Some(wait);
            wait
        };
        log.warn(format!("websocket closed: {reason}, reconnect in {}", duration_text(wait)));
        delivery.push_state(ConnectionState::Disconnected { reason, retry_in: wait });
        if !delivery.wait(wait, &cancel).await {
            return;
        }
    }
}

/// The delay after `current`: doubles while below `RECONNECT_DOUBLE_BELOW`, else stays. A
/// connection that lived at least `RECONNECT_RESET_AFTER` resets to `RECONNECT_FIRST_DELAY`.
pub fn next_delay(current: Duration, connection_lived: Duration) -> Duration {
    delay_after(current, connection_lived, &Options::default())
}

fn delay_after(current: Duration, connection_lived: Duration, options: &Options) -> Duration {
    if connection_lived >= options.reset_after {
        options.first_delay
    } else if current < options.double_below {
        current.saturating_mul(2)
    } else {
        current
    }
}

/// Decoded events on their way to the engine. Reading the socket never waits for the
/// engine: events queue here and leave whenever the channel has room, so a slow actor never
/// delays a pong and never looks like a dead socket.
pub(crate) struct Delivery {
    tx: mpsc::Sender<PubSubEvent>,
    pending: VecDeque<PubSubEvent>,
    /// Messages dropped since the queue was last empty.
    dropped: usize,
    log: Logger,
}

impl Delivery {
    fn new(tx: mpsc::Sender<PubSubEvent>, log: Logger) -> Self {
        Self { tx, pending: VecDeque::new(), dropped: 0, log }
    }

    /// Connection changes skip the backlog cap: the engine must always learn that the
    /// socket went down or came back, even when it has fallen behind on messages.
    fn push_state(&mut self, state: ConnectionState) {
        self.pending.push_back(PubSubEvent::Connection(state));
    }

    fn push(&mut self, event: PubSubEvent) {
        if self.pending.len() >= MAX_BACKLOG {
            if self.dropped == 0 {
                self.log.warn("websocket events dropped: the miner is not reading them");
            }
            self.dropped += 1;
            return;
        }
        self.pending.push_back(event);
    }

    /// Hands one queued event to the engine. Returns false once the engine dropped its
    /// receiver, which ends the connection. With nothing queued it only watches for that.
    /// Cancel safe: an event leaves the queue only together with a reserved slot.
    async fn deliver_one(&mut self) -> bool {
        if self.pending.is_empty() {
            self.tx.closed().await;
            return false;
        }
        let Ok(permit) = self.tx.reserve().await else {
            return false;
        };
        if let Some(event) = self.pending.pop_front() {
            permit.send(event);
        }
        if self.pending.is_empty() && self.dropped > 0 {
            self.log.warn(format!("websocket dropped {} events while the miner was busy", self.dropped));
            self.dropped = 0;
        }
        true
    }

    /// Sleeps `wait` while still delivering. Returns false when the task must end.
    async fn wait(&mut self, wait: Duration, cancel: &CancellationToken) -> bool {
        let until = Instant::now() + wait;
        loop {
            tokio::select! {
                () = cancel.cancelled() => return false,
                () = tokio::time::sleep_until(until) => return true,
                delivered = self.deliver_one() => if !delivered { return false },
            }
        }
    }
}

/// A wait as the reconnect line in the log shows it, such as `15s` or `4m0s`.
fn duration_text(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis == 0 {
        return "0s".to_owned();
    }
    if millis < 1000 {
        return format!("{millis}ms");
    }
    let total = duration.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds}s"),
        (0, _) => format!("{minutes}m{seconds}s"),
        _ => format!("{hours}h{minutes}m{seconds}s"),
    }
}
