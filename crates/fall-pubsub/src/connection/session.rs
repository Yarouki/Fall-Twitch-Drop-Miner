//! One connected socket: dial, keep the topics in sync, read frames, ping.

use std::collections::{BTreeSet, HashMap};

use chrono::Utc;
use fall_model::pubsub::ConnectionState;
use fall_model::{AccessToken, FallError, Logger, PubSubAuth, Topic};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::time::{Instant, MissedTickBehavior, interval_at, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, client_async_tls_with_config};
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{Delivery, Options};
use crate::decode::{Frame, decode_frame, decode_message, describe_drop_event};
use crate::frames::{listen, new_nonce, unlisten};
use crate::{proxy, topics};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Nonces of LISTEN and UNLISTEN frames Twitch has not answered yet. Twitch answers every
/// frame, so the map stays small; the cap only guards against a server that never does.
const MAX_OPEN_NONCES: usize = 256;
/// Twitch's PubSub frames are a few kilobytes. tungstenite's default of 64 MiB would let a
/// broken server or proxy hold that much per frame, so anything past 1 MiB ends the socket.
const MAX_MESSAGE_BYTES: usize = 1 << 20;
const MAX_LOGGED_CHARS: usize = 120;

pub(super) enum EndKind {
    /// Cancelled, or nobody reads the events or sets the topics any more.
    Stopped,
    Failed(String),
    /// A `RECONNECT` frame: dial again at once.
    ReconnectAsked,
}

pub(super) struct End {
    pub kind: EndKind,
    /// When the websocket handshake finished; `None` when it never did.
    pub connected_at: Option<Instant>,
}

/// Dials, then serves the socket until it ends. Events keep flowing to the engine while the
/// dial is in progress.
pub(super) async fn serve(
    options: &Options,
    auth: &PubSubAuth,
    topics: &mut watch::Receiver<BTreeSet<Topic>>,
    delivery: &mut Delivery,
    cancel: &CancellationToken,
    log: &Logger,
) -> End {
    let not_connected = |kind| End { kind, connected_at: None };
    let dialing = timeout(options.handshake_timeout, dial(&options.url, options.env));
    tokio::pin!(dialing);
    let socket = loop {
        tokio::select! {
            () = cancel.cancelled() => return not_connected(EndKind::Stopped),
            delivered = delivery.deliver_one() => if !delivered { return not_connected(EndKind::Stopped) },
            dialed = &mut dialing => match dialed {
                Ok(Ok(socket)) => break socket,
                Ok(Err(reason)) => return not_connected(EndKind::Failed(format!("connect: {reason}"))),
                Err(_) => return not_connected(EndKind::Failed("connect: the handshake timed out".to_owned())),
            },
        }
    };

    let connected_at = Instant::now();
    log.info("websocket connected");
    delivery.push_state(ConnectionState::Connected);
    let mut session =
        Session { socket, submitted: BTreeSet::new(), nonces: HashMap::new(), token: &auth.token, options, log };
    End { kind: session.run(topics, delivery, cancel).await, connected_at: Some(connected_at) }
}

async fn dial(url: &str, env: fn(&str) -> Option<String>) -> Result<Socket, String> {
    let parsed = Url::parse(url).map_err(|err| err.to_string())?;
    let host = parsed.host_str().ok_or("the address has no host")?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = parsed.port_or_known_default().ok_or("the address has no port")?;
    let stream = proxy::connect(host, port, env).await.map_err(|err| detail(&err))?;
    // Frames are small and latency matters more than packet count; a failure here only
    // costs that latency, so the connection goes on without it.
    let _ = stream.set_nodelay(true);
    let (socket, _response) =
        client_async_tls_with_config(url, stream, Some(socket_config()), None).await.map_err(|err| err.to_string())?;
    Ok(socket)
}

fn socket_config() -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE_BYTES)).max_frame_size(Some(MAX_MESSAGE_BYTES))
}

struct Session<'a> {
    socket: Socket,
    /// Topics this connection sent LISTEN for; empty after every reconnect.
    submitted: BTreeSet<Topic>,
    /// Nonce to topic, so a refused request names its topic in the log.
    nonces: HashMap<String, String>,
    token: &'a AccessToken,
    options: &'a Options,
    log: &'a Logger,
}

impl Session<'_> {
    async fn run(
        &mut self,
        topics: &mut watch::Receiver<BTreeSet<Topic>>,
        delivery: &mut Delivery,
        cancel: &CancellationToken,
    ) -> EndKind {
        let wanted = topics.borrow_and_update().clone();
        match self.sync_or_stop(&wanted, cancel).await {
            Some(Ok(())) => {}
            Some(Err(reason)) => return EndKind::Failed(format!("subscribe: {reason}")),
            None => return EndKind::Stopped,
        }
        let interval = self.options.ping_interval;
        let mut ping = interval_at(Instant::now() + interval, interval);
        ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut pong_deadline: Option<Instant> = None;

        loop {
            // Biased so a frame or pong that is already buffered is always read before the pong
            // deadline can fire; delivery comes before topic changes so a frame flood cannot
            // starve the engine of events.
            tokio::select! {
                biased;
                () = cancel.cancelled() => return EndKind::Stopped,
                frame = self.socket.next() => match frame {
                    None => return EndKind::Failed("Twitch closed the connection".to_owned()),
                    Some(Err(err)) => return EndKind::Failed(err.to_string()),
                    Some(Ok(Message::Text(text))) => {
                        if self.handle_text(text.as_str(), delivery) {
                            return EndKind::ReconnectAsked;
                        }
                    }
                    Some(Ok(Message::Pong(_))) => pong_deadline = None,
                    Some(Ok(Message::Close(frame))) => {
                        let code = frame.map(|frame| u16::from(frame.code).to_string()).unwrap_or_default();
                        return EndKind::Failed(format!("Twitch closed the connection {code}").trim_end().to_owned());
                    }
                    Some(Ok(_)) => {}
                },
                _ = ping.tick() => {
                    let ping = tokio::select! {
                        () = cancel.cancelled() => return EndKind::Stopped,
                        written = self.write(Message::Ping(Vec::new().into())) => written,
                    };
                    if let Err(reason) = ping {
                        return EndKind::Failed(format!("ping: {reason}"));
                    }
                    pong_deadline.get_or_insert(Instant::now() + self.options.pong_timeout);
                }
                () = sleep_until_some(pong_deadline) => {
                    self.log.warn("no pong after ping, reconnecting");
                    return EndKind::Failed("no pong after ping".to_owned());
                }
                delivered = delivery.deliver_one() => if !delivered { return EndKind::Stopped },
                changed = topics.changed() => {
                    if changed.is_err() {
                        return EndKind::Stopped;
                    }
                    let wanted = topics.borrow_and_update().clone();
                    match self.sync_or_stop(&wanted, cancel).await {
                        Some(Ok(())) => {}
                        Some(Err(reason)) => return EndKind::Failed(format!("resubscribe: {reason}")),
                        None => return EndKind::Stopped,
                    }
                }
            }
        }
    }

    /// A stalled peer can hold every frame for the write timeout, so `close` must not wait
    /// for a whole topic set to time out. `None` means cancelled.
    async fn sync_or_stop(
        &mut self,
        wanted: &BTreeSet<Topic>,
        cancel: &CancellationToken,
    ) -> Option<Result<(), String>> {
        tokio::select! {
            () = cancel.cancelled() => None,
            synced = self.sync(wanted) => Some(synced),
        }
    }

    /// UNLISTEN what is no longer wanted, then LISTEN what is new, one frame per topic.
    async fn sync(&mut self, wanted: &BTreeSet<Topic>) -> Result<(), String> {
        let diff = topics::diff(&self.submitted, wanted);
        for topic in diff.unlisten {
            let nonce = new_nonce();
            self.write(Message::text(unlisten(&topic, self.token, &nonce))).await?;
            self.remember(nonce, &topic);
            self.submitted.remove(&topic);
        }
        for topic in diff.listen {
            let nonce = new_nonce();
            self.write(Message::text(listen(&topic, self.token, &nonce))).await?;
            self.remember(nonce, &topic);
            self.submitted.insert(topic);
        }
        Ok(())
    }

    fn remember(&mut self, nonce: String, topic: &Topic) {
        if self.nonces.len() >= MAX_OPEN_NONCES {
            self.nonces.clear();
        }
        self.nonces.insert(nonce, topic.loggable());
    }

    /// Every frame gets a write deadline, so a stalled peer cannot hold the task for good.
    async fn write(&mut self, message: Message) -> Result<(), String> {
        match timeout(self.options.write_timeout, self.socket.send(message)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(err)) => Err(err.to_string()),
            Err(_) => Err("the write timed out".to_owned()),
        }
    }

    /// Returns true when Twitch asked for a reconnect.
    fn handle_text(&mut self, text: &str, delivery: &mut Delivery) -> bool {
        match decode_frame(text) {
            Err(err) => self.ignored(&err),
            Ok(Frame::Message { topic, message }) => match Topic::parse(&topic) {
                None => {
                    // The part after the last dot can be the ID of the account.
                    let kind = topic.rsplit_once('.').map_or(topic.as_str(), |(kind, _)| kind);
                    self.log.warn(format!("websocket message ignored: unknown topic {:?}", short(kind)));
                }
                Some(parsed) => {
                    if matches!(parsed, Topic::UserDropEvents(_)) {
                        self.log.call(format!("websocket user-drop-events: {}", describe_drop_event(&message)));
                    }
                    match decode_message(&parsed, &message, Utc::now()) {
                        Ok(Some(event)) => delivery.push(event),
                        Ok(None) => {}
                        Err(err) => self.ignored(&err),
                    }
                }
            },
            Ok(Frame::Response { nonce, error }) => {
                let topic = self.nonces.remove(&nonce);
                if !error.is_empty() {
                    let topic = topic.unwrap_or_else(|| "an unknown topic".to_owned());
                    self.log.warn(format!("websocket request refused for {topic}: {:?}", short(&error)));
                }
            }
            Ok(Frame::Reconnect) => return true,
            Ok(Frame::Other(_)) => {}
        }
        false
    }

    fn ignored(&self, err: &FallError) {
        self.log.warn(format!("websocket message ignored: {}", detail(err)));
    }
}

/// Text from the server goes into the log Debug-escaped and cut, so it cannot forge lines or
/// flood the log.
fn short(text: &str) -> String {
    text.chars().take(MAX_LOGGED_CHARS).collect()
}

async fn sleep_until_some(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// The inner text of an error, without the sentence the UI shows around it.
fn detail(err: &FallError) -> String {
    match err {
        FallError::Decode(text) | FallError::PubSub(text) | FallError::Transport(text) => text.clone(),
        other => other.to_string(),
    }
}
