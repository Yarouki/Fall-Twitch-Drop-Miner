//! The watch beat. Twitch's HLS playlist is a short rolling window, so the
//! engine polls it every ten seconds and each poll asks only for the segments it has not
//! asked for before. The variant address is kept for the whole broadcast; a new playback
//! token is fetched only for the first beat, a new broadcast, or when Twitch refuses the
//! address with 401, 403 or 404.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use fall_model::channel::normalize_login;
use fall_model::{FallError, Result, WatchBeat, WatchTarget};
use reqwest::{Method, StatusCode};
use serde_json::Value;
use tokio::time::Instant;

use crate::client::Setup;
use crate::consts::{
    ERROR_BODY_EXCERPT, MAX_SEGMENT_HEADS, MEDIA_BODY_LIMIT, MINUTE_WATCHED_INTERVAL, SEEN_SEGMENT_LIMIT, USHER_URL,
};
use crate::gql::GqlTransport;
use crate::http::{CommonHeaders, query_escape, read_limited, transport_error};
use crate::limiter::SpacingLimiter;
use crate::{ops, spade};

/// What a media request needs: the client, the common headers and the media limiter.
pub(crate) struct Media<'a> {
    pub http: &'a reqwest::Client,
    pub headers: &'a CommonHeaders,
    pub limiter: &'a SpacingLimiter,
    /// Skip variant, segment and beacon addresses that are not `https://`.
    pub https_only: bool,
}

impl Media<'_> {
    /// One rate-limited request; `close` adds `Connection: close` as the playlist GETs do.
    pub(crate) async fn request(&self, method: Method, url: &str, close: bool) -> Result<(StatusCode, Vec<u8>)> {
        self.limiter.wait().await;
        let mut request = self.headers.apply(self.http.request(method, url));
        if close {
            request = request.header(reqwest::header::CONNECTION, "close");
        }
        let response = request.send().await.map_err(transport_error)?;
        let status = response.status();
        let body = read_limited(response, MEDIA_BODY_LIMIT).await?;
        Ok((status, body))
    }
}

/// Everything one beat reads besides the session: where to send requests and who is
/// signed in.
pub(crate) struct Beat<'a> {
    pub setup: &'a Setup,
    pub gql: &'a GqlTransport,
    pub media: Media<'a>,
    /// The signed-in account, sent in the `minute-watched` event.
    pub user_id: &'a str,
}

/// What the beats of one broadcast share. A new channel or a new broadcast starts it over,
/// except for the beacon addresses, which belong to channels.
#[derive(Default)]
pub(crate) struct WatchSession {
    login: String,
    /// The broadcast ID the engine named last; empty while it named none.
    engine_broadcast: String,
    /// The broadcast ID of the last master playlist, which is the stream actually pulled.
    master_broadcast: Option<String>,
    variant_url: Option<String>,
    seen: SeenSegments,
    pub(crate) last_minute_watched: Option<Instant>,
    pub(crate) beacons: HashMap<String, String>,
}

/// The variant address carries the playback signature, so a debug print names only what is
/// cached, never an address.
impl std::fmt::Debug for WatchSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WatchSession")
            .field("login", &self.login)
            .field("engine_broadcast", &self.engine_broadcast)
            .field("master_broadcast", &self.master_broadcast)
            .field("variant_cached", &self.variant_url.is_some())
            .field("seen_segments", &self.seen.order.len())
            .field("beacons", &self.beacons.len())
            .finish_non_exhaustive()
    }
}

impl WatchSession {
    /// Starts over when the channel or the engine's broadcast ID changes. An ID the engine
    /// learns for the first time is the broadcast already being watched, not a new one.
    fn follow(&mut self, login: &str, broadcast_id: &str) {
        let new_broadcast =
            !broadcast_id.is_empty() && !self.engine_broadcast.is_empty() && self.engine_broadcast != broadcast_id;
        if self.login != login || new_broadcast {
            login.clone_into(&mut self.login);
            self.engine_broadcast.clear();
            self.master_broadcast = None;
            self.variant_url = None;
            self.forget_broadcast();
        }
        if !broadcast_id.is_empty() {
            broadcast_id.clone_into(&mut self.engine_broadcast);
        }
    }

    /// A fresh master playlist. One that names another broadcast than the last is a restart
    /// of the stream, so its segments and its minute clock start over.
    fn open(&mut self, variant_url: String, broadcast_id: Option<String>) {
        if let (Some(old), Some(new)) = (&self.master_broadcast, &broadcast_id)
            && old != new
        {
            self.forget_broadcast();
        }
        if broadcast_id.is_some() {
            self.master_broadcast = broadcast_id;
        }
        self.variant_url = Some(variant_url);
    }

    fn forget_broadcast(&mut self) {
        self.seen.clear();
        self.last_minute_watched = None;
    }

    /// The broadcast the `minute-watched` event names: the master playlist's, else the
    /// engine's.
    pub(crate) fn event_broadcast(&self) -> Option<&str> {
        self.master_broadcast
            .as_deref()
            .or_else(|| (!self.engine_broadcast.is_empty()).then_some(&*self.engine_broadcast))
    }

    /// True when no event went out on this broadcast for `MINUTE_WATCHED_INTERVAL`.
    pub(crate) fn minute_watched_due(&self, now: Instant) -> bool {
        self.last_minute_watched.is_none_or(|last| now.saturating_duration_since(last) >= MINUTE_WATCHED_INTERVAL)
    }
}

/// Segment addresses already asked for, oldest first, at most `SEEN_SEGMENT_LIMIT`.
#[derive(Default)]
struct SeenSegments {
    order: VecDeque<String>,
    known: HashSet<String>,
}

impl SeenSegments {
    fn contains(&self, url: &str) -> bool {
        self.known.contains(url)
    }

    fn insert(&mut self, url: &str) {
        if !self.known.insert(url.to_owned()) {
            return;
        }
        self.order.push_back(url.to_owned());
        if self.order.len() > SEEN_SEGMENT_LIMIT
            && let Some(oldest) = self.order.pop_front()
        {
            self.known.remove(&oldest);
        }
    }

    fn clear(&mut self) {
        self.order.clear();
        self.known.clear();
    }
}

/// One beat: poll the variant playlist, HEAD the newest `MAX_SEGMENT_HEADS` segments that
/// were not asked for yet, then send a `minute-watched` event when one is due. The login is
/// normalised first, so only a real login reaches the usher path. A playlist that is
/// refused, empty or unreadable, or a refused segment, fails the beat with
/// `FallError::Playlist`; a GraphQL or network failure keeps its own error, so a rejected
/// token still reads as `FallError::Unauthorized`. The event never fails the beat. Adds the
/// host of every segment it asked for to `hosts`, also when the segment failed.
pub(crate) async fn beat(
    ctx: &Beat<'_>,
    session: &mut WatchSession,
    target: &WatchTarget,
    hosts: &mut BTreeSet<String>,
) -> Result<WatchBeat> {
    let login = normalize_login(&target.login)
        .ok_or_else(|| FallError::Playlist("the channel name is not a Twitch login".to_owned()))?;
    session.follow(&login, &target.broadcast_id);
    let segments = poll_playlist(ctx, session, &login).await?;
    let new_segments = head_new_segments(&ctx.media, session, &segments, hosts).await?;
    let now = Instant::now();
    let minute_watched = if session.minute_watched_due(now) {
        // Stamped before sending, so a failing beacon is tried once a minute and not on every
        // beat.
        session.last_minute_watched = Some(now);
        Some(spade::send_minute_watched(ctx, session, target, &login).await)
    } else {
        None
    };
    Ok(WatchBeat { new_segments, minute_watched })
}

/// 401, 403 and 404 mean the playback token or the broadcast behind an address is gone.
fn needs_new_token(status: StatusCode) -> bool {
    matches!(status.as_u16(), 401 | 403 | 404)
}

/// The segment addresses of the variant playlist. A cached address that Twitch refuses is
/// replaced once within the same beat.
async fn poll_playlist(ctx: &Beat<'_>, session: &mut WatchSession, login: &str) -> Result<Vec<String>> {
    let mut reopened = false;
    loop {
        let variant_url = match &session.variant_url {
            Some(url) => url.clone(),
            None => {
                let (url, broadcast_id) = open_playlist(ctx, login).await?;
                session.open(url.clone(), broadcast_id);
                reopened = true;
                url
            }
        };
        let (status, body) = ctx.media.request(Method::GET, &variant_url, true).await?;
        if needs_new_token(status) && !reopened {
            session.variant_url = None;
            continue;
        }
        if status.as_u16() >= 400 {
            if needs_new_token(status) {
                session.variant_url = None;
            }
            return Err(FallError::Playlist(format!("variant request: status {}", status.as_u16())));
        }
        let segments = fall_parse::hls::segment_urls(&String::from_utf8_lossy(&body), ctx.media.https_only);
        if segments.is_empty() {
            return Err(FallError::Playlist("variant playlist has no segments".into()));
        }
        return Ok(segments);
    }
}

/// PlaybackAccessToken, then the usher master playlist with `Connection: close`. Returns the
/// last (lowest) `https://` variant and the broadcast ID the master names.
async fn open_playlist(ctx: &Beat<'_>, login: &str) -> Result<(String, Option<String>)> {
    let data = ctx.gql.post_one(ops::persisted(ops::PLAYBACK_TOKEN, Some(ops::playback_token_vars(login)))).await?;
    let token = fall_parse::playback::parse_playback_token(&data, login)?;
    let master_url = playlist_url_at(&ctx.setup.usher_url, login, &token.signature, &token.value);
    let (status, body) = ctx.media.request(Method::GET, &master_url, true).await?;
    if status.as_u16() >= 400 {
        return Err(FallError::Playlist(format!("playlist request: status {}", status.as_u16())));
    }
    let master = String::from_utf8_lossy(&body);
    if fall_parse::hls::is_error_body(&master) {
        return Err(FallError::Playlist(format!("playlist error: {}", usher_error_text(&body))));
    }
    let variant_url = fall_parse::hls::variant_url(&master, ctx.media.https_only)?;
    Ok((variant_url, fall_parse::hls::broadcast_id(&master)))
}

/// HEAD on each of the newest segments not asked for before; returns how many were sent. A
/// refused segment fails the beat and stays unasked, so the next beat tries it again while
/// the playlist still lists it.
async fn head_new_segments(
    media: &Media<'_>,
    session: &mut WatchSession,
    segments: &[String],
    hosts: &mut BTreeSet<String>,
) -> Result<usize> {
    let newest = segments.len().saturating_sub(MAX_SEGMENT_HEADS);
    let fresh: Vec<&String> = segments[newest..].iter().filter(|segment| !session.seen.contains(segment)).collect();
    let mut sent = 0;
    for segment in fresh {
        if let Some(host) = url::Url::parse(segment).ok().and_then(|url| url.host_str().map(str::to_owned)) {
            hosts.insert(host);
        }
        let (status, _) = media.request(Method::HEAD, segment, false).await?;
        if status != StatusCode::OK {
            if needs_new_token(status) {
                session.variant_url = None;
            }
            return Err(FallError::Playlist(format!("segment request: status {}", status.as_u16())));
        }
        session.seen.insert(segment);
        sent += 1;
    }
    Ok(sent)
}

/// `<USHER_URL>/<login>.m3u8?sig=<query_escape(signature)>&token=<query_escape(value)>`.
pub fn playlist_url(login: &str, signature: &str, value: &str) -> String {
    playlist_url_at(USHER_URL, login, signature, value)
}

fn playlist_url_at(usher_url: &str, login: &str, signature: &str, value: &str) -> String {
    format!("{usher_url}/{login}.m3u8?sig={}&token={}", query_escape(signature), query_escape(value))
}

/// The `error` texts of a usher JSON error. Usher's error objects echo the request URL, which
/// carries the playback token, so the body itself is never quoted.
fn usher_error_text(body: &[u8]) -> String {
    let parsed: Option<Value> = serde_json::from_slice(body).ok();
    let objects: Vec<Value> = match parsed {
        Some(Value::Array(items)) => items,
        Some(object @ Value::Object(_)) => vec![object],
        _ => Vec::new(),
    };
    let texts: Vec<&str> = objects.iter().filter_map(|object| object.get("error").and_then(Value::as_str)).collect();
    if texts.is_empty() {
        return "the answer was not a playlist".into();
    }
    texts.join("; ").chars().take(ERROR_BODY_EXCERPT).collect()
}
