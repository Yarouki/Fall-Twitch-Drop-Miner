//! Idle-list checks.

use std::collections::HashMap;
use std::sync::Arc;

use fall_model::{Channel, Result, TwitchApi};

/// Why the idle list was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdlePurpose {
    /// Walk the whole list for the first online channel.
    Walk,
    /// Check the channels above the watched one.
    Upgrade,
    /// The manual "next idle channel" action.
    Next,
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
