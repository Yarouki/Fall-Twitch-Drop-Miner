//! The mining state machine plus idle points watching.
//!
//! Shape: one actor task ([`actor`]) owns [`state::EngineState`]. It receives
//! [`command::Command`]s from the [`EngineHandle`], decoded PubSub events, and the results of
//! the network jobs it spawns ([`jobs`]). It never awaits Twitch itself, so commands are
//! answered at once even during a minute-long refresh. After every message it publishes an
//! `Arc<Snapshot>` on a watch channel; the Tauri layer reads only snapshots.
//!
//! Every decision is a pure function over plain data ([`rules`], [`ranking`], [`choose`],
//! [`channels`], [`ahead`], [`progress`], [`claims`], [`plan`], [`events`], [`settings`], [`watch_time`],
//! [`statistics`], [`views`]), unit-tested without a runtime.

pub mod actor;
pub mod ahead;
pub mod channels;
pub mod choose;
pub mod claims;
pub mod command;
pub mod consts;
pub mod deps;
pub mod events;
pub mod jobs;
pub mod lookup;
pub mod plan;
pub mod progress;
pub mod ranking;
pub mod rules;
pub mod settings;
pub mod snapshot;
pub mod state;
pub mod statistics;
pub mod topics;
pub mod views;
pub mod watch_time;

pub use actor::spawn;
pub use command::EngineHandle;
pub use deps::EngineDeps;
pub use snapshot::Snapshot;
