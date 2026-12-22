//! Short jobs triggered by live events.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use fall_model::{Channel, FallError, Logger, MinuteWatched, Result, TwitchApi, WatchBeat, WatchTarget};

use crate::consts::EVENT_CALL_TIMEOUT;

/// Runs `call` with `EVENT_CALL_TIMEOUT`; `what` names the call in the timeout error.
pub(crate) async fn limited<T>(what: &str, limit: Duration, call: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(limit, call).await.unwrap_or_else(|_| Err(FallError::Timeout(what.to_owned())))
}

/// Sleeps `delay`, then one stream check with `EVENT_CALL_TIMEOUT`.
pub async fn confirm_online(api: Arc<dyn TwitchApi>, login: String, delay: Duration) -> Result<Channel> {
    tokio::time::sleep(delay).await;
    limited("the stream check", EVENT_CALL_TIMEOUT, api.stream(&login)).await
}

/// Claims a drop with `EVENT_CALL_TIMEOUT`.
pub async fn claim(api: Arc<dyn TwitchApi>, claim_id: String) -> Result<bool> {
    limited("the drop claim", EVENT_CALL_TIMEOUT, api.claim_drop(&claim_id)).await
}

/// Deletes a notification with `EVENT_CALL_TIMEOUT`.
pub async fn delete_notification(api: Arc<dyn TwitchApi>, id: String) -> Result<()> {
    limited("the notification delete", EVENT_CALL_TIMEOUT, api.delete_notification(&id)).await
}

/// One beat with `EVENT_CALL_TIMEOUT`, optionally after `delay` (gap filler: none; after a
/// claim: `CLAIM_BEAT_DELAY`).
pub async fn beat(api: Arc<dyn TwitchApi>, target: WatchTarget, delay: Option<Duration>) -> Result<WatchBeat> {
    if let Some(delay) = delay {
        tokio::time::sleep(delay).await;
    }
    limited("the watch beat", EVENT_CALL_TIMEOUT, api.send_watch(&target)).await
}

/// The CALL lines of a successful beat: how many segments it asked for and, when one was
/// due, what the `minute-watched` event got back. The beacon is named by its host only.
pub(crate) fn log_beat(log: &Logger, name: &str, beat: &WatchBeat) {
    log.call(format!("Sending watch payload to: {name}, {} new segment(s)", beat.new_segments));
    match &beat.minute_watched {
        None => {}
        Some(MinuteWatched::Sent { host, status }) => {
            log.call(format!("minute-watched for {name} sent to {host}: status {status}"));
        }
        Some(MinuteWatched::Failed(error)) => log.call(format!("minute-watched for {name} failed: {error}")),
    }
}
