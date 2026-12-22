//! The one error type every Fall crate returns.
//!
//! The Display text is a full sentence, because the Tauri layer passes it to the UI as is.
//! None of the variants may carry a token.

use thiserror::Error;

/// Every failure a Fall crate reports.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FallError {
    /// GraphQL answered HTTP 401. The engine signs out but keeps the stored token row.
    #[error("Twitch rejected the token. Sign in again.")]
    Unauthorized,
    /// Validation refused the token (HTTP 401, foreign client ID, empty user ID).
    #[error("The Twitch token is invalid: {0}.")]
    InvalidToken(String),
    /// A redirect address or text held no access token.
    #[error("No Twitch access token was found.")]
    NoToken,
    /// An action needs a signed-in account.
    #[error("Fall is not signed in to Twitch.")]
    NotSignedIn,
    /// GraphQL answered with operation errors.
    #[error("Twitch refused {operation}: {}.", .messages.join("; "))]
    Gql { operation: String, messages: Vec<String> },
    /// An HTTP status Fall does not retry. `body` is at most 200 characters.
    #[error("Twitch answered with HTTP status {status}.")]
    HttpStatus { status: u16, body: String },
    /// Network or proxy failure. Built with `reqwest::Error::without_url`, so no URL (and no
    /// playback token in a query string) reaches the text.
    #[error("The request to Twitch failed: {0}")]
    Transport(String),
    /// A call did not finish within its time limit. The text names the call.
    #[error("Twitch did not answer in time: {0}.")]
    Timeout(String),
    /// A response that does not have the expected shape.
    #[error("Twitch sent an answer Fall cannot read: {0}")]
    Decode(String),
    /// The HLS watch beat failed (playlist, variant or segment).
    #[error("The stream playlist failed: {0}")]
    Playlist(String),
    /// MakePrediction came back with a mutation-level error code.
    #[error("Twitch did not take the prediction: {0}.")]
    PredictionRejected(String),
    /// `watch_channel` named a channel outside the tracked set.
    #[error("This channel is not tracked.")]
    ChannelUnknown,
    /// `watch_channel` named an offline channel.
    #[error("This channel is offline.")]
    ChannelOffline,
    /// `watch_channel` named a channel that earns no ranked campaign.
    #[error("No campaign can be earned on this channel.")]
    ChannelNoCampaign,
    /// A manual idle action while drops are mined.
    #[error("Fall is mining drops, so the idle channel cannot be changed now.")]
    MiningDrops,
    /// A manual idle switch found no online channel in the list.
    #[error("No channel in the idle list is online.")]
    NoIdleChannelOnline,
    /// A settings patch value out of range. The text names the field and the range.
    #[error("{0}")]
    InvalidSetting(String),
    /// The login window closed without a token.
    #[error("The sign-in window was closed before Twitch returned a token.")]
    SignInCancelled,
    /// A second sign-in started while the login window is open; the open window is focused.
    #[error("The sign-in window is already open.")]
    SignInOpen,
    /// The login window could not be built. The text is the window system's reason.
    #[error("The sign-in window could not open: {0}.")]
    Window(String),
    /// No sign-in finished within the login window's 10 minute limit.
    #[error("The sign-in window was closed because no sign-in finished within 10 minutes.")]
    SignInTimedOut,
    /// SQLite or file system failure in the store.
    #[error("The local database failed: {0}")]
    Store(String),
    /// A file or folder outside the database, such as the log folder. The text names no path,
    /// so the user's folder name stays out of the log.
    #[error("A file or folder could not be used: {0}")]
    Io(String),
    /// DPAPI failed to protect or unprotect the token.
    #[error("Encrypting or decrypting the token failed: {0}")]
    Crypto(String),
    /// The PubSub websocket refused a request (for example too many topics).
    #[error("The live connection to Twitch failed: {0}")]
    PubSub(String),
    /// The engine task has ended, so a command could not be delivered.
    #[error("The miner engine is not running.")]
    EngineGone,
    /// The work was cancelled by a stop, a sign-out or shutdown.
    #[error("The operation was cancelled.")]
    Cancelled,
}

/// Result with [`FallError`] as the default error.
pub type Result<T, E = FallError> = std::result::Result<T, E>;
