//! Bet results.

use fall_model::points::{
    BetResult, PredictionEvent, PredictionRecord, PredictionResult, PredictionResultKind, PredictionStatus,
};

/// The winner: `winning_outcome_id`, else the first outcome with `badge_version == "1"`.
pub fn winner(event: &PredictionEvent) -> Option<String> {
    if let Some(id) = event.winning_outcome_id.as_deref().filter(|id| !id.is_empty()) {
        return Some(id.to_owned());
    }
    event.outcomes.iter().find(|outcome| outcome.badge_version == "1").map(|outcome| outcome.id.clone())
}

/// Result from the channel topic, used when the user topic did not settle the bet first.
/// CANCELED is `Refunded` with the stake back. A win estimates the gross payout
/// `floor(bet * total / max(chosen, 1))`, adding the stake to both pools when the chosen
/// pool is smaller than the stake. Anything else is `Lose` with 0. `None` when the event is
/// not final.
pub fn settle_from_event(record: &PredictionRecord, event: &PredictionEvent) -> Option<(BetResult, i64)> {
    match event.status {
        PredictionStatus::Canceled => Some((BetResult::Refunded, record.points_bet)),
        // A resolved prediction without a readable winner stays PENDING: the user topic or the
        // 24 h sweep settles it, instead of a guessed LOSE that an exact result could not fix.
        PredictionStatus::Resolved => {
            let winner = winner(event)?;
            if winner != record.outcome_id {
                return Some((BetResult::Lose, 0));
            }
            Some((BetResult::Win, estimated_payout(record, event)))
        }
        _ => None,
    }
}

/// Result from `predictions-user-v1`: exact payout when Twitch sends it.
pub fn settle_from_result(record: &PredictionRecord, result: &PredictionResult) -> (BetResult, i64) {
    match result.kind {
        PredictionResultKind::Win => {
            let fallback = (record.points_bet as f64 * record.payout).floor() as i64;
            (BetResult::Win, result.points_won.unwrap_or(fallback))
        }
        PredictionResultKind::Lose => (BetResult::Lose, 0),
        PredictionResultKind::Refund => (BetResult::Refunded, record.points_bet),
    }
}

/// Gross payout of a won bet from the final pools. Twitch's totals sometimes lack the stake,
/// which would make a win nobody else backed look like stake times the whole pool, so the
/// stake is added to both pools in that case.
fn estimated_payout(record: &PredictionRecord, event: &PredictionEvent) -> i64 {
    let bet = i128::from(record.points_bet.max(0));
    let mut total: i128 = event.outcomes.iter().map(|outcome| i128::from(outcome.total_points.max(0))).sum();
    let mut chosen: i128 = event
        .outcomes
        .iter()
        .find(|outcome| outcome.id == record.outcome_id)
        .map_or(0, |outcome| i128::from(outcome.total_points.max(0)));
    if chosen < bet {
        total += bet;
        chosen += bet;
    }
    i64::try_from(bet * total / chosen.max(1)).unwrap_or(i64::MAX)
}
