//! Network parts of [`fall_points::PointsAction`]s.

use std::sync::Arc;

use fall_model::points::{ChannelPointsContext, PredictionBet};
use fall_model::{Result, TwitchApi};
use fall_points::actions;

use crate::consts::EVENT_CALL_TIMEOUT;
use crate::jobs::live::limited;

/// The result of one points job, fed back into `PointsState`.
#[derive(Debug)]
pub enum PointsJobOutcome {
    ChestClaimed { channel_id: String, outcome: Result<()> },
    Context { channel_id: String, outcome: Result<ChannelPointsContext> },
    BetBalance { event_id: String, outcome: Result<ChannelPointsContext> },
    BetPlaced { event_id: String, outcome: Result<()> },
}

/// ClaimCommunityPoints via `fall_points::actions`.
pub async fn claim_chest(api: Arc<dyn TwitchApi>, channel_id: String, claim_id: String) -> PointsJobOutcome {
    let outcome =
        limited("the chest claim", EVENT_CALL_TIMEOUT, actions::claim_chest(api.as_ref(), &channel_id, &claim_id))
            .await;
    PointsJobOutcome::ChestClaimed { channel_id, outcome }
}

/// ChannelPointsContext via `fall_points::actions`.
pub async fn poll(api: Arc<dyn TwitchApi>, channel_id: String, login: String) -> PointsJobOutcome {
    let outcome =
        limited("the channel points read", EVENT_CALL_TIMEOUT, actions::poll_channel(api.as_ref(), &login)).await;
    PointsJobOutcome::Context { channel_id, outcome }
}

/// Fresh balance before a bet.
pub async fn bet_balance(api: Arc<dyn TwitchApi>, event_id: String, login: String) -> PointsJobOutcome {
    let outcome =
        limited("the balance read for a bet", EVENT_CALL_TIMEOUT, actions::poll_channel(api.as_ref(), &login)).await;
    PointsJobOutcome::BetBalance { event_id, outcome }
}

/// MakePrediction.
pub async fn place_bet(api: Arc<dyn TwitchApi>, bet: PredictionBet) -> PointsJobOutcome {
    let outcome = limited("the prediction", EVENT_CALL_TIMEOUT, actions::place_bet(api.as_ref(), &bet)).await;
    PointsJobOutcome::BetPlaced { event_id: bet.event_id, outcome }
}
