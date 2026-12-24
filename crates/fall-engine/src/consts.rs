//! Every timer and limit of the engine. Declared once.

use std::time::Duration;

use fall_model::pubsub::MAX_TRACKED_CHANNELS;

/// Sleep after every step.
pub const STEP_PAUSE: Duration = Duration::from_secs(3);
/// Step sleep while stopped.
pub const STOPPED_SLEEP: Duration = Duration::from_secs(15);
/// Step sleep while signed out.
pub const LOGGED_OUT_SLEEP: Duration = Duration::from_secs(30);
/// Step sleep with no campaign and nothing idle to watch.
pub const NO_CAMPAIGN_SLEEP: Duration = Duration::from_secs(30);
/// Step sleep with a campaign but no live channel and nothing idle to watch.
pub const NO_LIVE_CHANNEL_SLEEP: Duration = Duration::from_secs(60);
/// Sleep after a failed beat, a silent leave or an overrun give-up.
pub const RECOVER_SLEEP: Duration = Duration::from_secs(10);
/// From the start of one watch beat to the start of the next. Twitch's playlist is a rolling
/// window of a few segments, and a beat every ten seconds stays inside it.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(10);
/// Staleness that makes the gap filler send a beat: one and a half intervals, so a mining
/// loop on time never meets it.
pub const HEARTBEAT_GAP: Duration = Duration::from_secs(15);
/// Gap filler and points tick period.
pub const TICK_INTERVAL: Duration = Duration::from_secs(5);
/// Delay of the beat after a websocket claim.
pub const CLAIM_BEAT_DELAY: Duration = Duration::from_secs(4);
/// Delay before a stream-up is confirmed with a stream check.
pub const ONLINE_CONFIRM_DELAY: Duration = Duration::from_secs(120);
/// Timeout of websocket-triggered calls (claim, notification delete, stream check, beat).
pub const EVENT_CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout of the token revoke on sign-out.
pub const REVOKE_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest time one watch beat counts as watched. A gap filler starts after [`HEARTBEAT_GAP`], so
/// only a pause or a sleeping PC leaves a longer gap.
pub const WATCH_TIME_MAX_GAP: chrono::Duration = chrono::Duration::seconds(30);
/// From one write of the collected watch time to the next.
pub const WATCH_TIME_WRITE_INTERVAL: Duration = Duration::from_secs(60);
/// Longest range of `get_statistics`, in days.
pub const STATISTICS_MAX_DAYS: u32 = 365;
/// Timeout of one store write from the actor. A second more than the store gives itself, so the
/// store ends the call: only it can take a write that still waits out of its queue.
pub const STORE_TIMEOUT: Duration = Duration::from_secs(6);
/// First failure backoff; doubles up to [`FAILURE_BACKOFF_MAX`].
pub const FAILURE_BACKOFF_FIRST: Duration = Duration::from_secs(15);
pub const FAILURE_BACKOFF_MAX: Duration = Duration::from_secs(300);
/// A held campaign yields to a tighter one only when slack differs by at least this.
pub const CAMPAIGN_SLACK_MARGIN: chrono::Duration = chrono::Duration::minutes(10);
/// Silence on the watched channel that logs one warning. Of 99 quiet stretches in three
/// days of logs 92 ended by themselves within this time: Twitch reports whole minutes and now and
/// then skips one.
pub const PROGRESS_WARN_AFTER: Duration = Duration::from_secs(150);
/// Silence on the watched channel that leaves it, as silent passes on time; the floor beside
/// [`PROGRESS_LEAVE_GRACE`], so slow passes never leave a channel on wall-clock time alone.
pub const PROGRESS_LEAVE_AFTER: Duration = Duration::from_secs(200);
/// Leaving a channel also needs this long without progress of any kind (GQL session,
/// websocket `drop-progress`, a minute more in the inventory). Twitch credits whole minutes and
/// the inventory is read every [`REFRESH_INTERVAL`], so the first minute after a switch can take
/// three refreshes to show; four minutes keeps one refresh to spare.
pub const PROGRESS_LEAVE_GRACE: Duration = Duration::from_secs(240);
/// [`PROGRESS_WARN_AFTER`] in beats: the silent streak counts beats, so the length holds while
/// beats run on time and stretches when a beat takes longer than `HEARTBEAT_INTERVAL`.
pub const PROGRESS_WARN_MISSES: u32 = beats_in(PROGRESS_WARN_AFTER);
/// [`PROGRESS_LEAVE_AFTER`] in beats.
pub const PROGRESS_LEAVE_MISSES: u32 = beats_in(PROGRESS_LEAVE_AFTER);
/// How long a channel left for silence is avoided.
pub const SILENT_LEAVE_COOLDOWN: chrono::Duration = chrono::Duration::minutes(10);
/// Silence on the active drop after which it is given up until the next refresh.
pub const OVERRUN_GIVE_UP_AFTER: Duration = Duration::from_secs(300);
/// [`OVERRUN_GIVE_UP_AFTER`] in beats: a drop's overrun counts silent beats, like the streak.
pub const MAX_OVERRUN_BEATS: i64 = beats_in(OVERRUN_GIVE_UP_AFTER) as i64;
/// A finished drop can be claimed until this long after its end.
pub const CLAIM_WINDOW: chrono::Duration = chrono::Duration::hours(24);
/// A refresh scans only campaigns that can progress within this window.
pub const SCAN_WINDOW: chrono::Duration = chrono::Duration::hours(1);
/// Games in the queue preview.
pub const QUEUE_PREVIEW: usize = 10;
/// Unwatchable-campaign warnings per scan.
pub const UNWATCHABLE_WARNING_LIMIT: usize = 3;
/// Scans in a row before a stranded campaign warns.
pub const STRANDED_WARNING_AFTER: u32 = 2;
/// A campaign that stays stranded warns again with every so many scans, about half an hour.
pub const STRANDED_REMINDER_EVERY: u32 = 30;
/// Allow-list channels whose stream is read per campaign (one batched request). A longer list
/// is cut to its busiest live channels first.
pub const ALLOW_LIST_LIMIT: usize = 20;
/// Allow-list channels whose viewers are counted per campaign, 100 a request.
pub const ALLOW_LIST_COUNT_LIMIT: usize = 1000;
/// Longest wait for the viewer counts of one scan batch. The scan has a fallback, so it does not
/// sit out the retries of a slow Twitch.
pub const VIEWER_COUNT_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a channel is watched before a busier one may take over. The pause keeps two channels
/// of similar size from trading places, and every move can cost the minute in progress.
pub const BUSIER_AFTER: chrono::Duration = chrono::Duration::minutes(15);
/// Viewers a channel needs to take over, in percent of the watched channel's.
pub const BUSIER_PERCENT: i64 = 150;
/// Directory size asked per game.
pub const DIRECTORY_SIZE: u32 = 20;
/// Busiest directory channels kept per game in a scan.
pub const DIRECTORY_KEEP: usize = 3;
/// Campaigns scanned per batch.
pub const SCAN_BATCH: usize = 8;
/// Candidate channels a scan collects before it stops: four for every tracked place.
pub const MAX_SCAN_CANDIDATES: usize = 4 * MAX_TRACKED_CHANNELS;
/// From one refresh (inventory, claims, channel scan) to the next. Twitch credits whole
/// minutes, so a shorter one would mostly read the same numbers again.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(60);
/// While idle-watching with a campaign that has no live channel, how often a drop channel is
/// looked for again.
pub const IDLE_DROP_RECHECK: Duration = Duration::from_secs(60);
/// How often Fall asks which of the channels that come before drops are live.
pub const AHEAD_RECHECK: Duration = Duration::from_secs(60);
/// How long a stream started by hand may be offline before Fall gives it up. A streamer whose
/// connection broke is back within minutes.
pub const PICK_GRACE: chrono::Duration = chrono::Duration::minutes(10);
/// How long a channel stays behind the drops after its stream ended. Twitch goes on naming a stream
/// for a moment after it is over.
pub const ENDED_COOLDOWN: chrono::Duration = chrono::Duration::minutes(1);
/// How long a live channel stays behind the drops after it took no beats for [`IDLE_STALE_AFTER`].
pub const REFUSED_COOLDOWN: chrono::Duration = chrono::Duration::minutes(10);
/// While points come before drops, a drop is named as at risk once it has to be started within
/// this time to be finished. It is about one long stream.
pub const RISK_WINDOW: chrono::Duration = chrono::Duration::hours(4);
/// Idle channel whose beats failed this long is re-checked with a stream call.
pub const IDLE_STALE_AFTER: Duration = Duration::from_secs(120);
/// Capacity of the command and PubSub event queues.
pub const QUEUE_CAPACITY: usize = 256;

/// How many beats fit in `span`: the silence thresholds keep their wall-clock length when the
/// beat interval changes.
const fn beats_in(span: Duration) -> u32 {
    (span.as_secs() / HEARTBEAT_INTERVAL.as_secs()) as u32
}

/// The longest game search sent to Twitch, in characters. A game name is rarely half of it.
pub const GAME_SEARCH_MAX_CHARS: usize = 60;
/// Longest wait for one read of the followed channels, queue behind another read included.
pub const FOLLOWED_READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Longest wait for the profile of the account, retries included.
pub const PROFILE_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a read of the followed channels is reused. The idle picker opens it often and the
/// list changes only when the person follows someone new.
pub const FOLLOWED_CACHE_TTL: Duration = Duration::from_secs(5 * 60);
/// How long the live flags of the followed channels are reused. Twitch is asked again on the
/// first read after that, so an idle picker left closed costs nothing.
pub const FOLLOWED_LIVE_TTL: Duration = Duration::from_secs(60);
/// Longest wait for the live flags. The list is already in hand by then, so a slow answer
/// shows every channel offline rather than holding the picker until the read gives up.
pub const FOLLOWED_LIVE_READ_TIMEOUT: Duration = Duration::from_secs(15);
