//! Thin async calls the engine's jobs run for [`crate::PointsAction`]s. They log nothing and
//! decide nothing: results go back into [`crate::PointsState`].

use fall_model::points::{ChannelPointsContext, PredictionBet};
use fall_model::{Result, TwitchApi};

/// ChannelPointsContext for a login (lowercased).
pub async fn poll_channel(api: &dyn TwitchApi, login: &str) -> Result<ChannelPointsContext> {
    api.channel_points_context(&login.to_lowercase()).await
}

/// ClaimCommunityPoints.
pub async fn claim_chest(api: &dyn TwitchApi, channel_id: &str, claim_id: &str) -> Result<()> {
    api.claim_community_points(channel_id, claim_id).await
}

/// MakePrediction. The transport may retry; `bet.transaction_id` stays the same.
pub async fn place_bet(api: &dyn TwitchApi, bet: &PredictionBet) -> Result<()> {
    api.make_prediction(bet).await
}

/// A fresh MakePrediction transaction ID (uuid v4). The engine makes one per bet and passes it
/// to [`crate::PointsState::on_bet_balance`]; a transport retry reuses it.
pub fn new_transaction_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
