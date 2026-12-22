//! Channel points: bonus chests, balances, watch streaks, idle-list choice and prediction
//! betting.
//!
//! Everything here is a pure decision over [`PointsState`] that returns [`PointsAction`]s.
//! The engine actor owns the state, executes the actions (network jobs, store writes,
//! timers) and feeds the results back. [`actions`] holds the thin async calls over
//! `fall_model::TwitchApi` that the engine's jobs run.

pub mod action;
pub mod actions;
pub mod book;
pub mod chest;
pub mod consts;
pub mod idle;
pub mod ledger;
pub mod settle;
pub mod sizing;
pub mod state;
pub mod strategy;
pub mod timing;

pub use action::PointsAction;
pub use state::PointsState;

use std::time::Duration;

use chrono::TimeDelta;

/// The rule constants are `std` durations; chrono needs a `TimeDelta` for time arithmetic.
/// Every constant fits, so the fallback never applies.
pub(crate) fn delta(duration: Duration) -> TimeDelta {
    TimeDelta::from_std(duration).unwrap_or(TimeDelta::MAX)
}
