//! The five prediction strategies. Pure.

use std::fmt;

use fall_model::BetStrategy;
use fall_model::points::{BetDiagnostics, PredictionOutcome};

use crate::consts::{VALUE_KELLY_SHARE, VALUE_MIN_EDGE, VALUE_MIN_PAYOUT, VALUE_MIN_VOTERS};

/// Why no bet is placed. Display is the log sentence.
#[derive(Debug, Clone, PartialEq)]
pub enum SkipReason {
    BettingOff,
    NotWatchedChannel,
    NotActive,
    FewerThanTwoOutcomes,
    NoVotes,
    NoPoints,
    GapTooSmall {
        gap: f64,
        required: u32,
    },
    NoValue,
    BalanceUnknown,
    BalanceBelowMinimum {
        balance: i64,
        minimum: i64,
    },
    AmountTooSmall,
    /// The bet time does not fit the calendar (a broken creation time or window).
    TimeOutOfRange,
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BettingOff => f.write_str("betting is off"),
            Self::NotWatchedChannel => f.write_str("the prediction is not on the watched channel"),
            Self::NotActive => f.write_str("the prediction no longer takes bets"),
            Self::FewerThanTwoOutcomes => f.write_str("the prediction has fewer than two outcomes"),
            Self::NoVotes => f.write_str("too few people have voted"),
            Self::NoPoints => f.write_str("nobody has bet any points yet"),
            Self::GapTooSmall { gap, required } => write!(f, "the vote gap of {gap:.1} % is below {required} %"),
            Self::NoValue => f.write_str("no outcome pays enough for its chance"),
            Self::BalanceUnknown => f.write_str("the channel points balance is unknown"),
            Self::BalanceBelowMinimum { balance, minimum } => {
                write!(f, "the balance of {balance} points is below the minimum of {minimum}")
            }
            Self::AmountTooSmall => f.write_str("the bet would be under 10 points or above the balance"),
            Self::TimeOutOfRange => f.write_str("the bet time is out of range"),
        }
    }
}

/// A strategy's verdict.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// Bet on `outcomes[index]`.
    Bet {
        index: usize,
        diagnostics: BetDiagnostics,
    },
    Skip(SkipReason),
}

/// Applies `strategy` to the latest outcomes. Fewer than two outcomes always skip. Ties in
/// MOST_VOTED, PERCENTAGE and HIGH_ODDS go to the earliest outcome.
pub fn choose(strategy: BetStrategy, outcomes: &[PredictionOutcome], gap_setting: u32) -> Choice {
    match strategy {
        BetStrategy::Value => value(outcomes),
        BetStrategy::Smart => smart(outcomes, gap_setting),
        BetStrategy::Percentage => percentage(outcomes),
        BetStrategy::HighOdds => high_odds(outcomes),
        BetStrategy::MostVoted => most_voted(outcomes),
    }
}

/// MOST_VOTED: most users; skip when that is 0.
pub fn most_voted(outcomes: &[PredictionOutcome]) -> Choice {
    if outcomes.len() < 2 {
        return Choice::Skip(SkipReason::FewerThanTwoOutcomes);
    }
    pick_largest(outcomes, |outcome| outcome.total_users as f64, SkipReason::NoVotes)
}

/// PERCENTAGE: most points; skip when that is 0.
pub fn percentage(outcomes: &[PredictionOutcome]) -> Choice {
    if outcomes.len() < 2 {
        return Choice::Skip(SkipReason::FewerThanTwoOutcomes);
    }
    pick_largest(outcomes, |outcome| outcome.total_points as f64, SkipReason::NoPoints)
}

/// HIGH_ODDS: `odds = sum(points) / points` for non-empty pools, else 0; skip when 0.
pub fn high_odds(outcomes: &[PredictionOutcome]) -> Choice {
    if outcomes.len() < 2 {
        return Choice::Skip(SkipReason::FewerThanTwoOutcomes);
    }
    let pool: i64 = outcomes.iter().map(points).sum();
    // An outcome nobody backed has odds 0, not infinite ones, or it would always win the pick.
    let odds =
        |outcome: &PredictionOutcome| if points(outcome) > 0 { pool as f64 / points(outcome) as f64 } else { 0.0 };
    pick_largest(outcomes, odds, SkipReason::NoPoints)
}

/// SMART: user shares; bet on the top when `|top% - second%| >= gap_setting`. Diagnostics
/// `top_pct`, `second_pct`, `gap` rounded to 0.1.
pub fn smart(outcomes: &[PredictionOutcome], gap_setting: u32) -> Choice {
    if outcomes.len() < 2 {
        return Choice::Skip(SkipReason::FewerThanTwoOutcomes);
    }
    let total: i64 = outcomes.iter().map(users).sum();
    if total <= 0 {
        return Choice::Skip(SkipReason::NoVotes);
    }
    let mut ranked: Vec<usize> = (0..outcomes.len()).collect();
    // A stable sort keeps Twitch's order among outcomes with the same number of users.
    ranked.sort_by_key(|&index| std::cmp::Reverse(users(&outcomes[index])));
    let share = |index: usize| users(&outcomes[index]) as f64 / total as f64 * 100.0;
    // The length guard above makes `ranked[0]` and `ranked[1]` safe.
    let (top, second) = (share(ranked[0]), share(ranked[1]));
    let gap = (top - second).abs();
    if gap < f64::from(gap_setting) {
        return Choice::Skip(SkipReason::GapTooSmall { gap: round_to(gap, 1), required: gap_setting });
    }
    let diagnostics = BetDiagnostics {
        top_pct: Some(round_to(top, 1)),
        second_pct: Some(round_to(second, 1)),
        gap: Some(round_to(gap, 1)),
        ..BetDiagnostics::default()
    };
    Choice::Bet { index: ranked[0], diagnostics }
}

/// VALUE: smoothed chance `(users+1)/(TU+n)`, payout `TP/points`, `ev = chance*payout - 1`;
/// eligible with payout >= 1.3, ev >= 0.10 and strictly better ev. Diagnostics `edge`
/// (rounded to 0.001) and `stake_fraction = ev/(payout-1) * 0.25`.
pub fn value(outcomes: &[PredictionOutcome]) -> Choice {
    if outcomes.len() < 2 {
        return Choice::Skip(SkipReason::FewerThanTwoOutcomes);
    }
    let total_users: i64 = outcomes.iter().map(users).sum();
    let total_points: i64 = outcomes.iter().map(points).sum();
    if total_users < VALUE_MIN_VOTERS {
        return Choice::Skip(SkipReason::NoVotes);
    }
    if total_points <= 0 {
        return Choice::Skip(SkipReason::NoPoints);
    }
    let smoothing = total_users as f64 + outcomes.len() as f64;
    let mut best: Option<(usize, f64, f64)> = None;
    for (index, outcome) in outcomes.iter().enumerate() {
        if points(outcome) <= 0 {
            continue;
        }
        let chance = (users(outcome) as f64 + 1.0) / smoothing;
        let payout = total_points as f64 / points(outcome) as f64;
        let ev = chance * payout - 1.0;
        let beats_best = best.is_none_or(|(_, best_ev, _)| ev > best_ev);
        if payout >= VALUE_MIN_PAYOUT && ev >= VALUE_MIN_EDGE && beats_best {
            best = Some((index, ev, payout));
        }
    }
    let Some((index, ev, payout)) = best else {
        return Choice::Skip(SkipReason::NoValue);
    };
    let kelly = ev / (payout - 1.0);
    let diagnostics = BetDiagnostics {
        edge: Some(round_to(ev, 3)),
        stake_fraction: Some(kelly * VALUE_KELLY_SHARE),
        ..BetDiagnostics::default()
    };
    Choice::Bet { index, diagnostics }
}

/// Twitch may leave a pool empty; a negative number would only be a decode slip, so it counts
/// as empty too.
fn points(outcome: &PredictionOutcome) -> i64 {
    outcome.total_points.max(0)
}

fn users(outcome: &PredictionOutcome) -> i64 {
    outcome.total_users.max(0)
}

/// The outcome with the largest key, or `empty` when that key is 0. The first one wins a tie.
fn pick_largest(outcomes: &[PredictionOutcome], key: impl Fn(&PredictionOutcome) -> f64, empty: SkipReason) -> Choice {
    let mut best: Option<(usize, f64)> = None;
    for (index, outcome) in outcomes.iter().enumerate() {
        let score = key(outcome);
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((index, score));
        }
    }
    match best {
        Some((index, score)) if score > 0.0 => Choice::Bet { index, diagnostics: BetDiagnostics::default() },
        _ => Choice::Skip(empty),
    }
}

/// Rounds to `digits` decimal places for the log and the history entry.
fn round_to(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}
