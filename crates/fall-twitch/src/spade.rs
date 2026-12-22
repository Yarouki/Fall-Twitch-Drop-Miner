//! The `minute-watched` event the web player sends once a minute. Twitch's drop counter does
//! not rely on the HLS requests alone, so the beat sends this event too.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{SecondsFormat, Utc};
use fall_model::{FallError, MinuteWatched, Result, WatchTarget};
use reqwest::Method;
use reqwest::header::{CONNECTION, CONTENT_TYPE};
use serde::Serialize;

use crate::consts::BEACON_CACHE_LIMIT;
use crate::http::{is_twitch_https, query_escape, transport_error};
use crate::watch::{Beat, Media, WatchSession};

/// The event. The fields are sent in the order they are declared here.
#[derive(Debug, Serialize)]
struct Event<'a> {
    event: &'static str,
    properties: Properties<'a>,
}

#[derive(Debug, Serialize)]
struct Properties<'a> {
    broadcast_id: &'a str,
    channel_id: &'a str,
    channel: &'a str,
    client_time: &'a str,
    game: &'a str,
    game_id: &'a str,
    hidden: bool,
    is_live: bool,
    live: bool,
    location: &'static str,
    logged_in: bool,
    minutes_logged: u32,
    muted: bool,
    player: &'static str,
    user_id: i64,
}

/// What the event names besides the fixed fields.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EventFields<'a> {
    pub broadcast_id: &'a str,
    pub channel_id: &'a str,
    pub login: &'a str,
    pub game_name: &'a str,
    pub game_id: &'a str,
    pub user_id: i64,
    pub client_time: &'a str,
}

/// The form body: `data=<base64 of the minified one-element JSON array>`, form-encoded.
pub(crate) fn event_body(fields: EventFields<'_>) -> Result<String> {
    let event = [Event {
        event: "minute-watched",
        properties: Properties {
            broadcast_id: fields.broadcast_id,
            channel_id: fields.channel_id,
            channel: fields.login,
            client_time: fields.client_time,
            game: fields.game_name,
            game_id: fields.game_id,
            hidden: false,
            is_live: true,
            live: true,
            location: "channel",
            logged_in: true,
            minutes_logged: 1,
            muted: false,
            player: "site",
            user_id: fields.user_id,
        },
    }];
    let json = serde_json::to_string(&event).map_err(|error| FallError::Decode(error.to_string()))?;
    Ok(format!("data={}", query_escape(&STANDARD.encode(json))))
}

/// Sends one event and reports what the beacon answered. Nothing here fails the beat.
pub(crate) async fn send_minute_watched(
    ctx: &Beat<'_>,
    session: &mut WatchSession,
    target: &WatchTarget,
    login: &str,
) -> MinuteWatched {
    match post(ctx, session, target, login).await {
        Ok((host, status)) => MinuteWatched::Sent { host, status },
        Err(error) => MinuteWatched::Failed(error.to_string()),
    }
}

async fn post(ctx: &Beat<'_>, session: &mut WatchSession, target: &WatchTarget, login: &str) -> Result<(String, u16)> {
    let broadcast_id = session
        .event_broadcast()
        .ok_or_else(|| FallError::Decode("no broadcast ID is known for the minute-watched event".into()))?
        .to_owned();
    let user_id: i64 =
        ctx.user_id.parse().map_err(|_| FallError::Decode("the signed-in user ID is not a number".into()))?;
    let client_time = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let body = event_body(EventFields {
        broadcast_id: &broadcast_id,
        channel_id: &target.channel_id,
        login,
        game_name: &target.game_name,
        game_id: &target.game_id,
        user_id,
        client_time: &client_time,
    })?;
    let beacon = beacon_for(ctx, session, login).await?;
    let host = url::Url::parse(&beacon).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_default();
    ctx.media.limiter.wait().await;
    let response = ctx
        .media
        .headers
        .apply(ctx.media.http.post(&beacon))
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(CONNECTION, "close")
        .body(body)
        .send()
        .await
        .map_err(transport_error)?;
    let status = response.status().as_u16();
    if status >= 400 {
        // The address may be outdated: the next event looks it up again.
        session.beacons.remove(login);
    }
    Ok((host, status))
}

/// The channel's beacon address, found once per channel and then kept.
async fn beacon_for(ctx: &Beat<'_>, session: &mut WatchSession, login: &str) -> Result<String> {
    if let Some(beacon) = session.beacons.get(login) {
        return Ok(beacon.clone());
    }
    let beacon = discover_beacon(ctx, login).await?;
    if session.beacons.len() >= BEACON_CACHE_LIMIT {
        session.beacons.clear();
    }
    session.beacons.insert(login.to_owned(), beacon.clone());
    Ok(beacon)
}

/// Channel page first; when it names no beacon, the settings script it loads.
async fn discover_beacon(ctx: &Beat<'_>, login: &str) -> Result<String> {
    let page = fetch_text(&ctx.media, &format!("{}/{login}", ctx.setup.channel_page_url)).await?;
    let found = match fall_parse::spade::beacon_url(&page) {
        Some(beacon) => beacon,
        None => {
            let script = fall_parse::spade::settings_script_url(&page)
                .ok_or_else(|| FallError::Decode("the channel page names no beacon address".into()))?;
            let script = checked_address(&script, ctx.media.https_only)?;
            let settings = fetch_text(&ctx.media, &script).await?;
            fall_parse::spade::beacon_url(&settings)
                .ok_or_else(|| FallError::Decode("the settings script names no beacon address".into()))?
        }
    };
    checked_address(&found, ctx.media.https_only)
}

async fn fetch_text(media: &Media<'_>, url: &str) -> Result<String> {
    let (status, body) = media.request(Method::GET, url, false).await?;
    if status.as_u16() >= 400 {
        return Err(FallError::HttpStatus { status: status.as_u16(), body: String::new() });
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// An address read from Twitch's page is used only when it is an `https://` Twitch address
/// with no user part. A streamer's title or bio is in that page too, so the scheme alone is
/// not enough. Against a local server `https_only` is off, which accepts plain HTTP.
fn checked_address(text: &str, https_only: bool) -> Result<String> {
    let refused = || FallError::Decode("the beacon address is not a Twitch https address".into());
    let url = url::Url::parse(text).map_err(|_| refused())?;
    let has_user = !url.username().is_empty() || url.password().is_some();
    let allowed = if https_only {
        is_twitch_https(&url)
    } else {
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
    };
    if has_user || !allowed {
        return Err(refused());
    }
    Ok(url.into())
}
