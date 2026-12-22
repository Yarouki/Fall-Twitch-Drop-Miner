//! Credentials and the identity Twitch reports for them.

use std::fmt;

use serde::Serialize;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// A Twitch OAuth access token.
///
/// Debug prints a placeholder and there is no Display, so a token cannot end up in a log
/// line or an error message by accident. Call [`AccessToken::expose`] only where the raw
/// text goes on the wire or into the encrypted store. The text is overwritten with zeros
/// when the value drops, so a decrypted token does not linger in freed memory.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessToken(String);

impl AccessToken {
    /// Wraps raw token text. Validation of its shape lives in `fall-twitch::auth`.
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    /// The raw token text.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Zeroize for AccessToken {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

impl Drop for AccessToken {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl ZeroizeOnDrop for AccessToken {}

impl fmt::Debug for AccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccessToken(***)")
    }
}

/// Who a validated token belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Identity {
    pub user_id: String,
    pub login: String,
}

/// How the signed-in account looks on Twitch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Profile {
    /// The name with the capitals its owner chose.
    pub display_name: String,
    /// Empty when Twitch named no picture.
    pub profile_image_url: String,
}

/// What a Twitch client needs besides the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    /// `X-Device-Id`, persisted once in the store.
    pub device_id: String,
}
