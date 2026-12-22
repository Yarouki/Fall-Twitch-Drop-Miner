//! Shared vocabulary of Fall.
//!
//! This crate is frozen while the other crates are implemented in parallel: a change here
//! is a request to the architect, never a local edit. It holds plain data, the error type,
//! the traits the engine depends on, and the JSON shapes the UI reads.

pub mod auth;
pub mod campaign;
pub mod channel;
pub mod clock;
pub mod dto;
pub mod error;
pub mod log;

pub mod points;
pub mod pubsub;
pub mod serde_util;
pub mod settings;
pub mod store;
pub mod time;
pub mod twitch;

pub use auth::{AccessToken, ClientConfig, Identity, Profile};
pub use campaign::{Benefit, Campaign, CurrentDrop, Drop, Game, Inventory};
pub use channel::{Channel, ChannelFace, FollowedChannel};
pub use clock::{Clock, SystemClock};
pub use error::{FallError, Result};
pub use log::{LogEntry, LogLevel, LogSink, Logger};

pub use pubsub::{PubSub, PubSubAuth, PubSubEvent, PubSubFactory, Topic};
pub use settings::{BetStrategy, PointsSettings, PointsSettingsPatch, PriorityMode, Settings, SettingsPatch};
pub use store::Store;
pub use twitch::{MinuteWatched, TwitchApi, TwitchConnector, WatchBeat, WatchTarget};
