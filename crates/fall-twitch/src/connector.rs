//! [`HttpConnector`]: builds and validates [`crate::TwitchClient`]s.

use std::sync::Arc;

use async_trait::async_trait;
use fall_model::{AccessToken, ClientConfig, Result, TwitchApi, TwitchConnector};

use crate::auth;
use crate::client::{Setup, TwitchClient};
use crate::http::{CommonHeaders, build_http_client};

/// The production connector. Each `connect` makes a new HTTP client, a new session ID and new
/// limiters, then validates the token before returning the client.
#[derive(Debug, Clone, Copy, Default)]
pub struct HttpConnector;

#[async_trait]
impl TwitchConnector for HttpConnector {
    async fn connect(&self, token: AccessToken, config: ClientConfig) -> Result<Arc<dyn TwitchApi>> {
        let http = build_http_client()?;
        let client = connect_with(http, Setup::twitch(), token, &config).await?;
        Ok(Arc::new(client))
    }

    async fn revoke(&self, token: AccessToken, config: ClientConfig) -> Result<()> {
        let http = build_http_client()?;
        revoke_with(&http, &Setup::twitch(), &token, &config).await
    }
}

/// The sign-in sequence after the HTTP client exists: validate, then build the client.
/// Only a valid token yields a client.
pub(crate) async fn connect_with(
    http: reqwest::Client,
    setup: Setup,
    token: AccessToken,
    config: &ClientConfig,
) -> Result<TwitchClient> {
    let identity = auth::validate_at(&setup.validate_url, &http, &token).await?;
    let headers = CommonHeaders::new(config.device_id.clone());
    Ok(TwitchClient::new(identity, token, http, headers, setup))
}

/// Revokes without a validated session, for sign-out after a 401.
pub(crate) async fn revoke_with(
    http: &reqwest::Client,
    setup: &Setup,
    token: &AccessToken,
    config: &ClientConfig,
) -> Result<()> {
    let headers = CommonHeaders::new(config.device_id.clone());
    auth::revoke_at(&setup.revoke_url, http, &headers, token).await
}
