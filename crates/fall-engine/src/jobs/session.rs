//! Network work behind sign-in, reload and sign-out, so the actor never awaits Twitch.

use std::sync::Arc;

use fall_model::{AccessToken, ClientConfig, Result, TwitchApi, TwitchConnector};

use crate::consts::REVOKE_TIMEOUT;
use crate::jobs::live::limited;

/// Builds and validates a client.
pub async fn connect(
    connector: Arc<dyn TwitchConnector>,
    token: AccessToken,
    config: ClientConfig,
) -> Result<Arc<dyn TwitchApi>> {
    connector.connect(token, config).await
}

/// Revokes with `REVOKE_TIMEOUT`: through the live client when there is one, else through
/// `TwitchConnector::revoke` (session lost after a 401 or a failed start-up validation).
pub async fn revoke(
    api: Option<Arc<dyn TwitchApi>>,
    connector: Arc<dyn TwitchConnector>,
    token: AccessToken,
    config: ClientConfig,
) -> Result<()> {
    match api {
        Some(api) => limited("the token revoke", REVOKE_TIMEOUT, api.revoke()).await,
        None => limited("the token revoke", REVOKE_TIMEOUT, connector.revoke(token, config)).await,
    }
}
