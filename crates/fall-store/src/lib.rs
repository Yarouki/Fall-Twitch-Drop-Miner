//! Fall's storage: one SQLite file in `%APPDATA%\Fall`, schema migrations, and the Twitch
//! token encrypted with Windows DPAPI (current-user scope). [`SqliteStore`] implements
//! `fall_model::Store`; every call runs on tokio's blocking pool.

pub mod balances;
pub mod claims;
mod convert;
pub mod db;
pub mod dpapi;
pub mod migrations;
pub mod paths;
pub mod predictions;
pub mod settings;
pub mod sqlite_store;
pub mod token;
pub mod watch_time;

pub use paths::{DataPaths, name_for};
pub use sqlite_store::SqliteStore;
