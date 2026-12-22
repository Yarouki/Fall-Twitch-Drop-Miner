//! One mining pass's network part: the beat, then the drop Twitch says is progressing.

use std::sync::Arc;

use fall_model::{CurrentDrop, Logger, Result, TwitchApi, WatchBeat, WatchTarget};

use super::live::{limited, log_beat};
use crate::consts::EVENT_CALL_TIMEOUT;

/// What the pass saw. The actor judges it with `progress::judge_pass`.
#[derive(Debug)]
pub struct PassOutcome {
    pub channel_id: String,
    pub beat: Result<WatchBeat>,
    /// Present only when the beat succeeded.
    pub current: Option<Result<Option<CurrentDrop>>>,
}

/// Beat (logs `CALL Sending watch payload to: <name>`), then `current_drop` for the channel.
/// The beat has the same time limit as the side beats: the client holds its watch state for
/// a whole beat, so a stuck one must not keep a post-claim beat waiting.
pub async fn run(api: Arc<dyn TwitchApi>, log: Logger, target: WatchTarget, display_name: String) -> PassOutcome {
    let beat = limited("the watch beat", EVENT_CALL_TIMEOUT, api.send_watch(&target)).await;
    let current = match &beat {
        Ok(done) => {
            log_beat(&log, &display_name, done);
            Some(api.current_drop(&target.channel_id).await)
        }
        Err(_) => None,
    };
    PassOutcome { channel_id: target.channel_id, beat, current }
}
