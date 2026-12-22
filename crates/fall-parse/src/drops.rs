//! Drop operations: current session, claim.

use fall_model::CurrentDrop;
use serde_json::Value;

use crate::value::{int_of, object_at, text};

/// Statuses of `claimDropRewards` that mean the drop is claimed.
pub const CLAIM_SUCCESS_STATUSES: [&str; 2] = ["ELIGIBLE_FOR_ALL", "DROP_INSTANCE_ALREADY_CLAIMED"];
/// An operation error containing this text also means "already claimed".
pub const ALREADY_CLAIMED_MARKER: &str = "ALREADY_CLAIMED";

/// Reads `currentUser.dropCurrentSession`. `None` for a null session or an empty `dropID`.
pub fn parse_current_drop(data: &Value) -> Option<CurrentDrop> {
    let session = object_at(data, &["currentUser", "dropCurrentSession"])?;
    let drop_id = text(session, "dropID");
    if drop_id.is_empty() {
        return None;
    }
    Some(CurrentDrop { drop_id, current_minutes: int_of(&session["currentMinutesWatched"]) })
}

/// True when `claimDropRewards.status` is one of [`CLAIM_SUCCESS_STATUSES`]. A null object or
/// another status is false.
pub fn parse_claim_status(data: &Value) -> bool {
    object_at(data, &["claimDropRewards"])
        .is_some_and(|claim| CLAIM_SUCCESS_STATUSES.contains(&text(claim, "status").as_str()))
}
