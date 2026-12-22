//! What the engine is built from. The collaborators are trait objects, so each can be replaced.

use std::sync::Arc;
use std::time::Duration;

use fall_model::{Clock, Logger, PubSubFactory, Store, TwitchConnector};

/// The engine's collaborators.
#[derive(Clone)]
pub struct EngineDeps {
    pub connector: Arc<dyn TwitchConnector>,
    pub pubsub: Arc<dyn PubSubFactory>,
    pub store: Arc<dyn Store>,
    pub clock: Arc<dyn Clock>,
    pub log: Logger,
    /// [`crate::consts::REFRESH_INTERVAL`] in the app.
    pub refresh_interval: Duration,
}
