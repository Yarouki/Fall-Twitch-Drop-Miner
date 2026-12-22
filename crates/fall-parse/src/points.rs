//! Channel points operations.

use fall_model::points::ChannelPointsContext;
use fall_model::{FallError, Result};
use serde_json::Value;

use crate::value::{int_of, object_at, text};

/// The rejection text when Twitch sends an error object without a code.
const UNNAMED_PREDICTION_ERROR: &str = "an error without a code";

/// Reads `community.channel.id` and `community.channel.self.communityPoints`: `balance` and
/// `availableClaim.id`. A null `communityPoints` means no points programme (`balance: None`).
pub fn parse_channel_points_context(data: &Value) -> Result<ChannelPointsContext> {
    let channel = object_at(data, &["community", "channel"])
        .ok_or_else(|| FallError::Decode("the channel points answer names no channel".to_owned()))?;
    let points = object_at(channel, &["self", "communityPoints"]);
    Ok(ChannelPointsContext {
        channel_id: text(channel, "id"),
        balance: points.map(|points| int_of(&points["balance"])),
        available_claim_id: points
            .and_then(|points| object_at(points, &["availableClaim"]))
            .map(|claim| text(claim, "id"))
            .filter(|id| !id.is_empty()),
    })
}

/// Reads `makePrediction.error`. A non-null error is `FallError::PredictionRejected(code)`.
pub fn parse_make_prediction(data: &Value) -> Result<()> {
    // Twitch rejects a bet with HTTP 200 and no top-level error, so only this field tells a
    // placed bet from a refused one.
    // Indexing a missing key or a non-object yields Null, never a panic.
    let error = &data["makePrediction"]["error"];
    let code = match error {
        Value::Null => return Ok(()),
        Value::String(code) => code.clone(),
        other => text(other, "code"),
    };
    let code = if code.is_empty() { UNNAMED_PREDICTION_ERROR.to_owned() } else { code };
    Err(FallError::PredictionRejected(code))
}
