//! Frames Fall sends. One frame per topic, never batched.

use fall_model::{AccessToken, Topic};
use serde_json::json;

use crate::consts::NONCE_LENGTH;

/// `{"type":"LISTEN","data":{"topics":["<topic>"],"auth_token":"<raw token>"},"nonce":"<30 hex>"}`.
/// The token has no `OAuth ` prefix. The returned text is not wiped after sending:
/// tungstenite takes ownership of it and copies it into its own write buffer, so wiping this
/// string would leave the token in memory all the same.
pub fn listen(topic: &Topic, token: &AccessToken, nonce: &str) -> String {
    frame("LISTEN", topic, token, nonce)
}

/// The UNLISTEN frame, same shape as [`listen`].
pub fn unlisten(topic: &Topic, token: &AccessToken, nonce: &str) -> String {
    frame("UNLISTEN", topic, token, nonce)
}

fn frame(kind: &str, topic: &Topic, token: &AccessToken, nonce: &str) -> String {
    json!({
        "type": kind,
        "data": {"topics": [topic.wire()], "auth_token": token.expose()},
        "nonce": nonce,
    })
    .to_string()
}

/// 30 random lowercase hex characters.
pub fn new_nonce() -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0u8; NONCE_LENGTH.div_ceil(2)];
    rand::fill(&mut bytes);
    bytes
        .iter()
        .flat_map(|byte| [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0x0f)]])
        .take(NONCE_LENGTH)
        .map(char::from)
        .collect()
}
