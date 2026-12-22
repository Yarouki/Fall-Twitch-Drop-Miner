//! `GET https://id.twitch.tv/oauth2/validate`.

use fall_model::{FallError, Result};
use serde_json::Value;

use crate::value::text;

/// The fields Fall reads from a validate answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidateAnswer {
    pub user_id: String,
    pub login: String,
    pub client_id: String,
}

/// Reads `user_id`, `login`, `client_id`. An empty `user_id` is `FallError::InvalidToken`.
/// The first-party client check lives in `fall-twitch::auth`.
pub fn parse_validate(body: &Value) -> Result<ValidateAnswer> {
    let user_id = text(body, "user_id");
    if user_id.is_empty() {
        return Err(FallError::InvalidToken("Twitch named no user for it".to_owned()));
    }
    Ok(ValidateAnswer { user_id, login: text(body, "login"), client_id: text(body, "client_id") })
}
