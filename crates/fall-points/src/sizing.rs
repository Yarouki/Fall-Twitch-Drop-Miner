//! Bet size.

use fall_model::{BetStrategy, PointsSettings};

use crate::consts::MIN_BET_POINTS;

/// Points to bet with `balance`. VALUE: `min(floor(B*stake_fraction), max)`, 0 unless
/// `10 <= a <= B`. Others: `floor(B*pct/100)`, capped at max, raised to 10, 0 when above B.
/// 0 means skip. Vectors: 100,000 gives 5,000; 10,000 gives 500; 50 gives 10; 5 gives 0.
pub fn bet_amount(strategy: BetStrategy, balance: i64, settings: &PointsSettings, stake_fraction: Option<f64>) -> i64 {
    if balance <= 0 {
        return 0;
    }
    let amount = match strategy {
        BetStrategy::Value => {
            let Some(fraction) = stake_fraction else { return 0 };
            // Float to int casts saturate, so a nonsense fraction cannot wrap around.
            let stake = (balance as f64 * fraction).floor() as i64;
            let stake = stake.min(settings.bet_max_points);
            return if (MIN_BET_POINTS..=balance).contains(&stake) { stake } else { 0 };
        }
        _ => balance.saturating_mul(i64::from(settings.bet_percentage)) / 100,
    };
    let amount = amount.min(settings.bet_max_points).max(MIN_BET_POINTS);
    if amount <= balance { amount } else { 0 }
}
