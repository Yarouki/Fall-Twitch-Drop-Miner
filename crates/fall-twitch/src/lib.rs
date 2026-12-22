//! Talking to Twitch over HTTP: the GraphQL transport with its limits and retries, the
//! persisted-operation table, token validation and revocation, the sign-in URL and the HLS
//! watch beat with its `minute-watched` event. [`TwitchClient`] implements `fall_model::TwitchApi`; [`HttpConnector`]
//! implements `fall_model::TwitchConnector`.
//!
//! Cancellation is by dropping the future: every sleep and request ends with it.

pub mod auth;
pub mod batch;
pub mod client;
pub mod connector;
pub mod consts;
pub mod follows;
pub mod gql;
pub mod http;
pub mod inventory;
pub mod limiter;
pub mod ops;
mod spade;
pub mod watch;

pub use client::TwitchClient;
pub use connector::HttpConnector;
