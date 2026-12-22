//! Checks of the channels watched for points.

use std::collections::HashMap;
use std::sync::Arc;

use fall_model::{Channel, Result, TwitchApi};

/// Why the channels were checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdlePurpose {
    /// Walk the whole list for the first online channel.
    Walk,
    /// Look for a channel that comes before drops, among the logins `asked`.
    Ahead { asked: Vec<String> },
    /// Check the channels above the watched one, among the logins `asked`.
    Upgrade { asked: Vec<String> },
    /// The manual "next idle channel" action.
    Next,
    /// A person starts the stream of this login.
    ByHand { login: String },
    /// Beats of the watched idle channel failed for `IDLE_STALE_AFTER`.
    Stale,
}

/// Stream state of the checked logins, keyed by lowercase login.
pub type IdleAnswer = HashMap<String, Channel>;

/// One batched stream call for `logins`.
pub async fn check(api: Arc<dyn TwitchApi>, logins: Vec<String>) -> Result<IdleAnswer> {
    if logins.is_empty() {
        return Ok(IdleAnswer::new());
    }
    api.streams(&logins).await
}
