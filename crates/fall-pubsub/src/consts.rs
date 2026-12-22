//! PubSub timing and addresses.

use std::time::Duration;

pub const PUBSUB_URL: &str = "wss://pubsub-edge.twitch.tv/v1";
/// A WebSocket control-frame PING (opcode 0x9, empty payload) every 3 minutes, never the JSON
/// `{"type":"PING"}`. Twitch is silent while nothing progresses, so only a missing PONG tells
/// a dead connection from a quiet one.
pub const PING_INTERVAL: Duration = Duration::from_secs(180);
/// No PONG within this time closes the socket.
pub const PONG_TIMEOUT: Duration = Duration::from_secs(10);
/// Write deadline for a ping.
pub const PING_WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// TLS and websocket handshake limit.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(45);
/// First reconnect delay; doubles while below [`RECONNECT_DOUBLE_BELOW`], so the sequence is
/// 15 s, 30 s, 60 s, 120 s, 240 s, 240 s, ...
pub const RECONNECT_FIRST_DELAY: Duration = Duration::from_secs(15);
pub const RECONNECT_DOUBLE_BELOW: Duration = Duration::from_secs(180);
/// A connection that stayed up this long resets the delay to [`RECONNECT_FIRST_DELAY`].
/// Without the reset, a few drops over days would make every later reconnect wait 4 minutes.
pub const RECONNECT_RESET_AFTER: Duration = Duration::from_secs(180);
/// A `RECONNECT` frame redials at once, but only on a connection that lived this long, so a
/// server that answers every dial with `RECONNECT` meets the normal backoff instead of a busy
/// loop.
pub const RECONNECT_AT_ONCE_AFTER: Duration = Duration::from_secs(10);
/// Length of the lowercase hex nonce on LISTEN and UNLISTEN.
pub const NONCE_LENGTH: usize = 30;
