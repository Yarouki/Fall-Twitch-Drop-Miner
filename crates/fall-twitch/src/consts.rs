//! Fixed facts about Twitch's endpoints and Fall's request budget.

use std::time::Duration;

/// Android app client ID, sent on every GQL and media request. The web ID fails Twitch's
/// integrity check on drop operations.
pub const CLIENT_ID: &str = "kd1unb4b3q4t58fwlpcbzcbnm76a8fp";
/// Android app user agent.
pub const USER_AGENT: &str =
    "Dalvik/2.1.0 (Linux; U; Android 16; SM-S911B Build/TP1A.220624.014) tv.twitch.android.app/31.8.0/3108006";
/// Web client ID: accepted at validate, tried last at revoke.
pub const WEB_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";
/// Mobile web client ID: accepted at validate, tried first at revoke.
pub const MOBILE_WEB_CLIENT_ID: &str = "r8s4dac0uhzifbpu9sjdiwzctle17ff";
/// Client IDs a validated token may belong to.
pub const FIRST_PARTY_CLIENT_IDS: [&str; 3] = [CLIENT_ID, WEB_CLIENT_ID, MOBILE_WEB_CLIENT_ID];
/// Revoke tries these client IDs in this order.
pub const REVOKE_CLIENT_ORDER: [&str; 3] = [MOBILE_WEB_CLIENT_ID, CLIENT_ID, WEB_CLIENT_ID];
/// `Accept-Language` on every request.
pub const ACCEPT_LANGUAGE: &str = "en-US";

pub const VALIDATE_URL: &str = "https://id.twitch.tv/oauth2/validate";
pub const REVOKE_URL: &str = "https://id.twitch.tv/oauth2/revoke";
pub const GQL_URL: &str = "https://gql.twitch.tv/gql";
/// Master playlist: `<USHER_URL>/<login>.m3u8?sig=..&token=..`.
pub const USHER_URL: &str = "https://usher.ttvnw.net/api/channel/hls";
/// A channel page is `<CHANNEL_PAGE_URL>/<login>`; it names the beacon `minute-watched`
/// events go to.
pub const CHANNEL_PAGE_URL: &str = "https://www.twitch.tv";
/// Domains Fall follows a redirect to and takes a beacon or settings script from, with their
/// subdomains. A playlist names its media addresses itself, and those only have to be `https`.
pub const TWITCH_DOMAINS: [&str; 4] = ["twitch.tv", "ttvnw.net", "twitchcdn.net", "jtvnw.net"];
/// Redirects one request may follow.
pub const MAX_REDIRECTS: usize = 5;
/// Twitch's login page; the sign-in URL adds `client_id` and `redirect_params`.
pub const LOGIN_PAGE_URL: &str = "https://www.twitch.tv/login";
/// Where Twitch sends the browser with `#access_token=...` after sign-in.
pub const SIGN_IN_REDIRECT_URI: &str = "https://www.twitch.tv/";

/// GQL requests per second (spacing limiter, one call per 200 ms).
pub const GQL_RATE_PER_SECOND: u32 = 5;
/// Usher, variant and segment requests per second (one per 50 ms).
pub const MEDIA_RATE_PER_SECOND: u32 = 20;
/// Segments a beat sends HEAD to: the newest ones, which a player would fetch next.
pub const MAX_SEGMENT_HEADS: usize = 10;
/// Segment addresses a broadcast remembers as already asked for. A CDN can serve an older
/// copy of the playlist for a moment, so some history is kept; the cap bounds a long stream.
pub const SEEN_SEGMENT_LIMIT: usize = 256;
/// Gap between two `minute-watched` events on one broadcast, just under the minute the event
/// reports.
pub const MINUTE_WATCHED_INTERVAL: Duration = Duration::from_secs(59);
/// Beacon addresses remembered, one per channel; the map starts over past this.
pub const BEACON_CACHE_LIMIT: usize = 32;
/// Operations per batched GQL request.
pub const GQL_BATCH_SIZE: usize = 20;
/// Batches or scan jobs in flight at once.
pub const SCAN_WORKERS: usize = 8;
/// GQL attempts per call.
pub const GQL_ATTEMPTS: u32 = 4;
/// Backoff unit: attempt `n` (0-based) sleeps `(n + 1) * 2 s` after a failure.
pub const GQL_BACKOFF_STEP: Duration = Duration::from_secs(2);
/// Sleep before the one retry of a `service error` or `PersistedQueryNotFound` body.
pub const GQL_RETRYABLE_SLEEP: Duration = Duration::from_secs(5);
/// Characters of an unexpected body quoted in an error.
pub const ERROR_BODY_EXCERPT: usize = 200;

/// Body read caps.
pub const VALIDATE_BODY_LIMIT: usize = 64 * 1024;
pub const GQL_BODY_LIMIT: usize = 8 * 1024 * 1024;
pub const MEDIA_BODY_LIMIT: usize = 4 * 1024 * 1024;
pub const OAUTH_BODY_LIMIT: usize = 64 * 1024;

/// Longest wait for one answer. A beat that waits longer than `HEARTBEAT_INTERVAL` of the
/// engine would delay the next one, and a failed request is retried anyway.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest wait for a connection to open.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// TCP keep-alive.
pub const TCP_KEEPALIVE: Duration = Duration::from_secs(30);
/// Idle connections kept per host.
pub const MAX_IDLE_PER_HOST: usize = 10;
/// A bare token is exactly this many ASCII letters and digits.
pub const TOKEN_LENGTH: usize = 30;
