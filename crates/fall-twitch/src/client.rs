//! [`TwitchClient`]: one validated token with its HTTP client and limiters.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use fall_model::points::{ChannelPointsContext, PredictionBet};
use fall_model::{
    AccessToken, Channel, ChannelFace, CurrentDrop, FallError, FollowedChannel, Game, Identity, Inventory, Profile,
    Result, TwitchApi, WatchBeat, WatchTarget,
};
use serde_json::Value;

use crate::consts::{
    CHANNEL_PAGE_URL, GQL_BATCH_SIZE, GQL_RATE_PER_SECOND, GQL_URL, MEDIA_RATE_PER_SECOND, REVOKE_URL, USHER_URL,
    VALIDATE_URL,
};
use crate::gql::{GqlTransport, RetryTiming};
use crate::http::CommonHeaders;
use crate::limiter::SpacingLimiter;
use crate::{auth, follows, inventory, ops, watch};

/// Where a client sends its requests and how fast. The app uses [`Setup::twitch`]; a
/// local server can stand in for every address.
#[derive(Debug, Clone)]
pub(crate) struct Setup {
    pub gql_url: String,
    pub usher_url: String,
    /// A channel page is `<channel_page_url>/<login>`.
    pub channel_page_url: String,
    pub validate_url: String,
    pub revoke_url: String,
    pub timing: RetryTiming,
    pub gql_rate: u32,
    pub media_rate: u32,
    /// Variant, segment, settings script and beacon addresses must be `https://`; others are
    /// skipped. Off only against a local server, which speaks plain HTTP.
    pub media_https_only: bool,
}

impl Setup {
    pub(crate) fn twitch() -> Self {
        Self {
            gql_url: GQL_URL.into(),
            usher_url: USHER_URL.into(),
            channel_page_url: CHANNEL_PAGE_URL.into(),
            validate_url: VALIDATE_URL.into(),
            revoke_url: REVOKE_URL.into(),
            timing: RetryTiming::TWITCH,
            gql_rate: GQL_RATE_PER_SECOND,
            media_rate: MEDIA_RATE_PER_SECOND,
            media_https_only: true,
        }
    }
}

/// A signed-in client. Built only by [`crate::HttpConnector`] after validation. One GQL and
/// one media limiter per client: with one account they are the whole budget.
#[derive(Debug)]
pub struct TwitchClient {
    pub(crate) identity: Identity,
    pub(crate) token: AccessToken,
    pub(crate) http: reqwest::Client,
    pub(crate) headers: CommonHeaders,
    pub(crate) gql: GqlTransport,
    pub(crate) media_limiter: Arc<SpacingLimiter>,
    pub(crate) setup: Setup,
    segment_hosts: Mutex<SegmentHosts>,
    /// Held for a whole beat, so two beats never ask for the same segment twice.
    pub(crate) watch: tokio::sync::Mutex<watch::WatchSession>,
}

/// Segment hosts this session has seen, and those not yet handed to the engine.
#[derive(Debug, Default)]
struct SegmentHosts {
    seen: BTreeSet<String>,
    unreported: Vec<String>,
}

impl TwitchClient {
    /// A client for a token that has already been validated as `identity`.
    pub(crate) fn new(
        identity: Identity,
        token: AccessToken,
        http: reqwest::Client,
        headers: CommonHeaders,
        setup: Setup,
    ) -> Self {
        let limiter = Arc::new(SpacingLimiter::per_second(setup.gql_rate));
        let gql = GqlTransport::new(http.clone(), token.clone(), headers.clone(), limiter)
            .with_endpoint(setup.gql_url.clone(), setup.timing);
        let media_limiter = Arc::new(SpacingLimiter::per_second(setup.media_rate));
        Self {
            identity,
            token,
            http,
            headers,
            gql,
            media_limiter,
            setup,
            segment_hosts: Mutex::default(),
            watch: tokio::sync::Mutex::default(),
        }
    }

    async fn post_one(&self, op: ops::Operation, variables: Value) -> Result<Value> {
        self.gql.post_one(ops::persisted(op, Some(variables))).await
    }

    /// A raw query for public data, sent with the token. A first-party client may refuse query
    /// text that comes with a user token, so a refused query goes again without it.
    async fn post_public(&self, operation: Value) -> Result<Value> {
        match self.gql.post_one(operation.clone()).await {
            Err(error) if refused_the_request(&error) => self.gql.post_one_public(operation).await,
            answer => answer,
        }
    }
}

/// Twitch refused the request itself, as opposed to failing to answer it. A 429, a 5xx or a
/// service error has already used every attempt, and a second pass without the token would
/// only double the wait.
fn refused_the_request(error: &FallError) -> bool {
    use crate::gql::envelope::{RETRYABLE_MESSAGES, TRANSIENT_MESSAGES};
    match error {
        FallError::HttpStatus { status, .. } => matches!(status, 400 | 403 | 422),
        FallError::Gql { messages, .. } => messages.iter().all(|message| {
            !RETRYABLE_MESSAGES.contains(&message.as_str()) && !TRANSIENT_MESSAGES.contains(&message.as_str())
        }),
        _ => false,
    }
}

/// Drops empty and repeated entries, so a batch asks Twitch about one thing once.
fn unique(values: &[String]) -> Vec<&str> {
    let mut seen = HashSet::new();
    values.iter().map(|value| value.trim()).filter(|value| !value.is_empty() && seen.insert(*value)).collect()
}

#[async_trait]
impl TwitchApi for TwitchClient {
    fn identity(&self) -> &Identity {
        &self.identity
    }

    async fn fetch_inventory(&self) -> Result<Inventory> {
        inventory::fetch_inventory(&self.gql, &self.identity.user_id, chrono::Utc::now()).await
    }

    async fn game_directory(&self, slug: &str, limit: u32) -> Result<Vec<Channel>> {
        let limit = if limit == 0 { ops::DIRECTORY_DEFAULT_LIMIT } else { limit };
        let data = self.post_one(ops::GAME_DIRECTORY, ops::game_directory_vars(slug, limit)).await?;
        Ok(fall_parse::directory::parse_game_directory(&data))
    }

    async fn stream(&self, login: &str) -> Result<Channel> {
        let data = self.post_one(ops::STREAM_INFO, ops::stream_info_vars(login)).await?;
        fall_parse::stream::parse_stream_info(&data).ok_or(FallError::ChannelUnknown)
    }

    async fn streams(&self, logins: &[String]) -> Result<HashMap<String, Channel>> {
        let mut channels = HashMap::new();
        for chunk in unique(logins).chunks(GQL_BATCH_SIZE) {
            let operations: Vec<Value> = chunk
                .iter()
                .map(|login| ops::persisted(ops::STREAM_INFO, Some(ops::stream_info_vars(login))))
                .collect();
            let partial = self.gql.post_partial(&operations).await?;
            for channel in partial.data.iter().filter_map(fall_parse::stream::parse_stream_info) {
                let login = channel.login.to_lowercase();
                if !login.is_empty() {
                    channels.insert(login, channel);
                }
            }
        }
        Ok(channels)
    }

    async fn current_drop(&self, channel_id: &str) -> Result<Option<CurrentDrop>> {
        let data = self.post_one(ops::CURRENT_DROP, ops::current_drop_vars(channel_id)).await?;
        Ok(fall_parse::drops::parse_current_drop(&data))
    }

    async fn claim_drop(&self, claim_id: &str) -> Result<bool> {
        match self.post_one(ops::CLAIM_DROP, ops::claim_drop_vars(claim_id)).await {
            Ok(data) => Ok(fall_parse::drops::parse_claim_status(&data)),
            // Twitch still counted the claim when it says it already happened.
            Err(FallError::Gql { messages, .. })
                if messages.iter().any(|m| m.contains(fall_parse::drops::ALREADY_CLAIMED_MARKER)) =>
            {
                Ok(true)
            }
            Err(error) => Err(error),
        }
    }

    async fn delete_notification(&self, notification_id: &str) -> Result<()> {
        if notification_id.is_empty() {
            return Ok(());
        }
        self.post_one(ops::DELETE_NOTIFICATION, ops::delete_notification_vars(notification_id)).await.map(drop)
    }

    async fn send_watch(&self, target: &WatchTarget) -> Result<WatchBeat> {
        let ctx = watch::Beat {
            setup: &self.setup,
            gql: &self.gql,
            media: watch::Media {
                http: &self.http,
                headers: &self.headers,
                limiter: &self.media_limiter,
                https_only: self.setup.media_https_only,
            },
            user_id: &self.identity.user_id,
        };
        let mut hosts = BTreeSet::new();
        let beat = watch::beat(&ctx, &mut *self.watch.lock().await, target, &mut hosts).await;
        let mut known = self.segment_hosts.lock().unwrap_or_else(PoisonError::into_inner);
        for host in hosts {
            if known.seen.insert(host.clone()) {
                known.unreported.push(host);
            }
        }
        beat
    }

    fn new_segment_hosts(&self) -> Vec<String> {
        std::mem::take(&mut self.segment_hosts.lock().unwrap_or_else(PoisonError::into_inner).unreported)
    }

    async fn revoke(&self) -> Result<()> {
        auth::revoke_at(&self.setup.revoke_url, &self.http, &self.headers, &self.token).await
    }

    async fn channel_points_context(&self, login: &str) -> Result<ChannelPointsContext> {
        let data = self.post_one(ops::CHANNEL_POINTS_CONTEXT, ops::channel_points_context_vars(login)).await?;
        fall_parse::points::parse_channel_points_context(&data)
    }

    async fn claim_community_points(&self, channel_id: &str, claim_id: &str) -> Result<()> {
        self.post_one(ops::CLAIM_COMMUNITY_POINTS, ops::claim_community_points_vars(channel_id, claim_id))
            .await
            .map(drop)
    }

    /// The variables are built once, so every retry inside the transport resends the same
    /// `transactionID` and Twitch can drop a duplicate bet.
    async fn make_prediction(&self, bet: &PredictionBet) -> Result<()> {
        let data = self.post_one(ops::MAKE_PREDICTION, ops::make_prediction_vars(bet)).await?;
        fall_parse::points::parse_make_prediction(&data)
    }

    async fn search_games(&self, query: &str) -> Result<Vec<Game>> {
        let data = self.post_public(ops::raw(ops::SEARCH_GAMES, ops::search_games_vars(query))).await?;
        Ok(fall_parse::search::parse_game_search(&data))
    }

    async fn followed_channels(&self) -> Result<Vec<FollowedChannel>> {
        follows::fetch_followed(&self.gql).await
    }

    /// One request per [`ops::LIVE_LOGINS_PER_REQUEST`] logins, in turn. The limiter paces
    /// them either way, and a follow list rarely needs more than one. A failed batch fails the
    /// whole read: a picker that marks some channels from a partial answer would show the rest
    /// as offline without saying so.
    async fn live_viewers(&self, logins: &[String]) -> Result<HashMap<String, i64>> {
        let mut live = HashMap::new();
        for batch in unique(logins).chunks(ops::LIVE_LOGINS_PER_REQUEST) {
            let data = self.post_public(ops::raw(ops::LIVE_CHANNELS, ops::live_channels_vars(batch))).await?;
            let found = fall_parse::follows::parse_live_viewers(&data)
                .ok_or_else(|| FallError::Decode("the live channels answer has no list of users.".into()))?;
            live.extend(found);
        }
        Ok(live)
    }

    async fn channel_faces(&self, ids: &[String], logins: &[String]) -> Result<Vec<ChannelFace>> {
        let vars = ops::channel_faces_vars(ids, logins);
        let data = self.post_public(ops::raw(ops::CHANNEL_FACES, vars)).await?;
        fall_parse::follows::parse_channel_faces(&data)
            .ok_or_else(|| FallError::Decode("the channel pictures answer has no list of users.".into()))
    }

    async fn own_profile(&self) -> Result<Profile> {
        let vars = ops::profile_vars(&self.identity.login);
        let data = self.post_public(ops::raw(ops::PROFILE, vars)).await?;
        fall_parse::follows::parse_profile(&data)
            .ok_or_else(|| FallError::Decode("the profile answer has no user.".into()))
    }
}
