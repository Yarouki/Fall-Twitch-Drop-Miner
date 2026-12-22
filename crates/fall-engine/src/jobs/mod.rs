//! Network work the actor spawns. A job takes owned inputs, calls `TwitchApi`, uses the pure
//! modules for decisions it needs mid-flight, and returns a [`JobResult`] tagged with the
//! generation it started in. Jobs may log; they never touch `EngineState`.

pub mod idle;
pub mod live;
pub mod mine;
pub mod pick;
pub mod points;
pub mod refresh;
pub mod scan;
pub mod session;

use std::sync::Arc;

use fall_model::{AccessToken, Channel, CurrentDrop, FallError, Identity, Result, TwitchApi, WatchBeat};

use crate::command::Reply;

/// Why a client was built, and who waits for the answer.
pub enum ConnectPurpose {
    /// The stored token at start-up.
    Boot,
    /// `Command::SignIn`: store the token only after validation.
    SignIn(Reply<Identity>),
    /// `Command::Reload`.
    Reload(Reply<()>),
}

/// A finished job, sent back to the actor. Results of an older generation are dropped,
/// except that a pending reply is still answered with `FallError::Cancelled`.
pub enum JobResult {
    /// `TwitchConnector::connect` finished. The token travels back so PubSub can use it.
    Connected {
        generation: u64,
        purpose: ConnectPurpose,
        token: AccessToken,
        outcome: Result<Arc<dyn TwitchApi>>,
    },
    /// The revoke of a sign-out finished (with `REVOKE_TIMEOUT`); a failure is a warning and
    /// the token row is deleted anyway.
    SignedOut {
        reply: Reply<fall_model::dto::SignOutResult>,
        outcome: Result<()>,
    },
    Refreshed {
        generation: u64,
        outcome: Result<refresh::RefreshOutcome>,
    },
    Mined {
        generation: u64,
        outcome: mine::PassOutcome,
    },
    Picked {
        generation: u64,
        outcome: Result<Option<(Channel, String)>>,
    },
    IdleChecked {
        generation: u64,
        purpose: idle::IdlePurpose,
        outcome: Result<idle::IdleAnswer>,
    },
    Beat {
        generation: u64,
        channel_id: String,
        outcome: Result<WatchBeat>,
    },
    OnlineConfirmed {
        generation: u64,
        channel_id: String,
        outcome: Result<Channel>,
    },
    WebsocketClaimed {
        generation: u64,
        drop_id: String,
        outcome: Result<bool>,
    },
    NotificationDeleted {
        generation: u64,
        outcome: Result<()>,
    },
    Progress {
        generation: u64,
        outcome: Result<Option<CurrentDrop>>,
    },
    Points {
        generation: u64,
        outcome: points::PointsJobOutcome,
    },
    /// A `PointsAction::ScheduleBet` timer fired (a spawned sleep, aborted on `CancelBet`).
    BetDue {
        generation: u64,
        event_id: String,
    },
}

impl JobResult {
    /// The generation a job started in. Session results carry their own rule (the session
    /// epoch for `Connected`, none for `SignedOut`).
    pub(crate) fn generation(&self) -> Option<u64> {
        match self {
            Self::Connected { .. } | Self::SignedOut { .. } => None,
            Self::Refreshed { generation, .. }
            | Self::Mined { generation, .. }
            | Self::Picked { generation, .. }
            | Self::IdleChecked { generation, .. }
            | Self::Beat { generation, .. }
            | Self::OnlineConfirmed { generation, .. }
            | Self::WebsocketClaimed { generation, .. }
            | Self::NotificationDeleted { generation, .. }
            | Self::Progress { generation, .. }
            | Self::Points { generation, .. }
            | Self::BetDue { generation, .. } => Some(*generation),
        }
    }

    /// Twitch answered this job with a 401, which says the token itself is refused.
    pub(crate) fn rejects_token(&self) -> bool {
        fn refused<T>(outcome: &Result<T>) -> bool {
            matches!(outcome, Err(FallError::Unauthorized))
        }
        match self {
            Self::Connected { .. } | Self::SignedOut { .. } | Self::BetDue { .. } => false,
            Self::Refreshed { outcome, .. } => refused(outcome),
            Self::Mined { outcome, .. } => refused(&outcome.beat) || outcome.current.as_ref().is_some_and(refused),
            Self::Picked { outcome, .. } => refused(outcome),
            Self::IdleChecked { outcome, .. } => refused(outcome),
            Self::Beat { outcome, .. } => refused(outcome),
            Self::NotificationDeleted { outcome, .. } => refused(outcome),
            Self::OnlineConfirmed { outcome, .. } => refused(outcome),
            Self::WebsocketClaimed { outcome, .. } => refused(outcome),
            Self::Progress { outcome, .. } => refused(outcome),
            Self::Points { outcome, .. } => match outcome {
                points::PointsJobOutcome::ChestClaimed { outcome, .. }
                | points::PointsJobOutcome::BetPlaced { outcome, .. } => refused(outcome),
                points::PointsJobOutcome::Context { outcome, .. }
                | points::PointsJobOutcome::BetBalance { outcome, .. } => refused(outcome),
            },
        }
    }
}
