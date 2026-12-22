//! Channel points commands.

use chrono::{DateTime, Duration, Utc};
use fall_engine::views;
use fall_model::dto::{
    ActionResult, BalanceHistoryResponse, ChannelBalancesResponse, FollowedChannelsResponse, PointsStatus,
    PredictionsResponse,
};
use fall_model::points::{BetResult, PointsEventRecord, PredictionRecord};
use fall_store::predictions::HISTORY_MAX;
use tauri::State;

use super::{CommandResult, limit_or, message};
use crate::state::AppState;

/// Default `get_predictions` limit.
pub const PREDICTIONS_DEFAULT_LIMIT: u32 = 100;
/// Longest `get_balance_history` range in days.
pub const HISTORY_MAX_DAYS: u32 = 365;

/// How many bets `get_predictions` reads; the store keeps no more than `HISTORY_MAX`.
pub fn predictions_limit(limit: Option<u32>) -> u32 {
    limit_or(limit, PREDICTIONS_DEFAULT_LIMIT).min(HISTORY_MAX)
}

/// Start of a balance history range of `days`, clamped to 1..=365.
pub fn history_since(now: DateTime<Utc>, days: u32) -> DateTime<Utc> {
    now - Duration::days(i64::from(days.clamp(1, HISTORY_MAX_DAYS)))
}

/// Points earned today: the sum of today's `points-earned` events.
pub fn earned_today(events: &[PointsEventRecord]) -> i64 {
    events.iter().map(|event| event.points).sum()
}

/// Net result of the bets settled in `[from, to)`. `points_won` is the gross payout, so a
/// win or a loss nets `points_won - points_bet`; a refund returns the stake and nets zero.
pub fn prediction_net(records: &[PredictionRecord], (from, to): (DateTime<Utc>, DateTime<Utc>)) -> i64 {
    records
        .iter()
        .filter(|record| matches!(record.result, BetResult::Win | BetResult::Lose))
        .filter(|record| record.settled_at.is_some_and(|at| from <= at && at < to))
        .map(|record| record.points_won - record.points_bet)
        .sum()
}

#[tauri::command]
pub async fn get_points_status(state: State<'_, AppState>) -> CommandResult<PointsStatus> {
    let snapshot = state.engine.snapshot();
    let today = state.clock.local_day(state.clock.now());
    // Like the claim counts in `get_status`: a failed number is logged and shown as zero, so
    // the rest of the panel still arrives.
    let earned = match state.store.points_events(today.0, today.1).await {
        Ok(events) => earned_today(&events),
        Err(error) => {
            state.log.warn(format!("could not read today's channel points: {error}"));
            0
        }
    };
    let net = match state.store.predictions(HISTORY_MAX).await {
        Ok(records) => prediction_net(&records, today),
        Err(error) => {
            state.log.warn(format!("could not read today's predictions: {error}"));
            0
        }
    };
    Ok(views::points_status(&snapshot, earned, net, today))
}

#[tauri::command]
pub async fn get_channel_balances(state: State<'_, AppState>) -> CommandResult<ChannelBalancesResponse> {
    let records = state.store.balances().await.map_err(message)?;
    let today = state.clock.local_day(state.clock.now());
    Ok(views::channel_balances(records, &state.engine.snapshot(), today))
}

/// `days` is clamped to 1..=365.
#[tauri::command]
pub async fn get_balance_history(
    state: State<'_, AppState>,
    channel_id: String,
    days: u32,
) -> CommandResult<BalanceHistoryResponse> {
    let since = history_since(state.clock.now(), days);
    let points = state.store.balance_history(&channel_id, since).await.map_err(message)?;
    Ok(BalanceHistoryResponse { channel_id, points })
}

#[tauri::command]
pub async fn get_predictions(state: State<'_, AppState>, limit: Option<u32>) -> CommandResult<PredictionsResponse> {
    let predictions = state.store.predictions(predictions_limit(limit)).await.map_err(message)?;
    Ok(PredictionsResponse { predictions })
}

/// Refused with an error while drops are mined.
#[tauri::command]
pub async fn next_idle_channel(state: State<'_, AppState>) -> CommandResult<ActionResult> {
    state.engine.next_idle_channel().await.map_err(message)?;
    Ok(ActionResult::OK)
}

/// Watches a channel for its points, ahead of every drop, until its stream ends.
#[tauri::command]
pub async fn watch_for_points(state: State<'_, AppState>, login: String) -> CommandResult<ActionResult> {
    state.engine.watch_for_points(login).await.map_err(message)?;
    Ok(ActionResult::OK)
}

/// Leaves the points channel that comes before drops.
#[tauri::command]
pub async fn back_to_drops(state: State<'_, AppState>) -> CommandResult<ActionResult> {
    state.engine.back_to_drops().await.map_err(message)?;
    Ok(ActionResult::OK)
}

/// The channels the account follows, for the idle list picker.
#[tauri::command]
pub async fn get_followed_channels(state: State<'_, AppState>) -> CommandResult<FollowedChannelsResponse> {
    let channels = state.engine.followed_channels().await.map_err(message)?;
    Ok(FollowedChannelsResponse { channels: channels.as_ref().clone() })
}
