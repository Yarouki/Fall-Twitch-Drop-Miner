//! Prediction history rows (at most [`HISTORY_MAX`] kept, oldest dropped).

use chrono::{DateTime, Utc};
use fall_model::Result;
use fall_model::points::{BetResult, PayoutSource, PredictionRecord};
use rusqlite::{Connection, params};

use crate::convert::{
    json_column, json_text, optional_time_column, sql_error, time_column, time_text, wire_column, wire_name,
};

/// Rows kept.
pub const HISTORY_MAX: u32 = 500;

const COLUMNS: &str = "event_id, channel_id, channel_login, title, strategy, outcome_id, outcome_title, \
     points_bet, result, points_won, placed_at, settled_at, diagnostics, market, payout, voters, transaction_id";

/// Inserts a bet before MakePrediction is sent. A second bet on the same event is an error: the engine places one
/// bet per event, so a duplicate is a bug worth seeing in the log.
pub fn insert(connection: &mut Connection, record: &PredictionRecord) -> Result<()> {
    let strategy = wire_name(&record.strategy)?;
    let result = wire_name(&record.result)?;
    let diagnostics = json_text(&record.diagnostics)?;
    let market = json_text(&record.market)?;
    let transaction = connection.transaction().map_err(sql_error)?;
    transaction
        .execute(
            &format!(
                "INSERT INTO predictions ({COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)"
            ),
            params![
                record.event_id,
                record.channel_id,
                record.channel_login,
                record.title,
                strategy,
                record.outcome_id,
                record.outcome_title,
                record.points_bet,
                result,
                record.points_won,
                time_text(record.placed_at),
                record.settled_at.map(time_text),
                diagnostics,
                market,
                record.payout,
                record.voters,
                record.transaction_id
            ],
        )
        .map_err(sql_error)?;
    transaction
        .execute(
            "DELETE FROM predictions WHERE event_id NOT IN
             (SELECT event_id FROM predictions ORDER BY placed_at DESC, rowid DESC LIMIT ?1)",
            [HISTORY_MAX],
        )
        .map_err(sql_error)?;
    transaction.commit().map_err(sql_error)
}

/// Removes the `PENDING` row of an event Twitch refused; a settled row stays.
pub fn delete_pending(connection: &mut Connection, event_id: &str) -> Result<bool> {
    let removed = connection
        .execute(
            "DELETE FROM predictions WHERE event_id = ?1 AND result = ?2",
            params![event_id, wire_name(&BetResult::Pending)?],
        )
        .map_err(sql_error)?;
    Ok(removed > 0)
}

/// Only `PENDING` or `UNKNOWN` rows change (a late result may overwrite UNKNOWN).
pub fn settle(
    connection: &mut Connection,
    event_id: &str,
    result: BetResult,
    points_won: i64,
    at: DateTime<Utc>,
    source: PayoutSource,
) -> Result<bool> {
    let changed = connection
        .execute(
            "UPDATE predictions SET result = ?2, points_won = ?3, settled_at = ?4
             WHERE event_id = ?1 AND result IN (?5, ?6)",
            params![
                event_id,
                wire_name(&result)?,
                points_won,
                time_text(at),
                wire_name(&BetResult::Pending)?,
                wire_name(&BetResult::Unknown)?
            ],
        )
        .map_err(sql_error)?;
    if changed > 0 || source != PayoutSource::Exact || result != BetResult::Win {
        return Ok(changed > 0);
    }
    // The channel topic settled this WIN with an estimate; the user topic's exact payout
    // replaces it. The settle time stays the first one.
    let corrected = connection
        .execute(
            "UPDATE predictions SET points_won = ?2 WHERE event_id = ?1 AND result = ?3",
            params![event_id, points_won, wire_name(&BetResult::Win)?],
        )
        .map_err(sql_error)?;
    Ok(corrected > 0)
}

/// `PENDING` rows placed before the cut-off become `UNKNOWN`; returns how many.
pub fn expire(connection: &mut Connection, placed_before: DateTime<Utc>) -> Result<u64> {
    let changed = connection
        .execute(
            "UPDATE predictions SET result = ?1 WHERE result = ?2 AND placed_at < ?3",
            params![wire_name(&BetResult::Unknown)?, wire_name(&BetResult::Pending)?, time_text(placed_before)],
        )
        .map_err(sql_error)?;
    Ok(changed as u64)
}

pub fn recent(connection: &Connection, limit: u32) -> Result<Vec<PredictionRecord>> {
    let mut statement = connection
        .prepare(&format!("SELECT {COLUMNS} FROM predictions ORDER BY placed_at DESC, rowid DESC LIMIT ?1"))
        .map_err(sql_error)?;
    let rows = statement
        .query_map([limit], |row| {
            Ok(PredictionRecord {
                event_id: row.get(0)?,
                channel_id: row.get(1)?,
                channel_login: row.get(2)?,
                title: row.get(3)?,
                strategy: wire_column(row, 4)?,
                outcome_id: row.get(5)?,
                outcome_title: row.get(6)?,
                points_bet: row.get(7)?,
                result: wire_column(row, 8)?,
                points_won: row.get(9)?,
                placed_at: time_column(row, 10)?,
                settled_at: optional_time_column(row, 11)?,
                diagnostics: json_column(row, 12)?,
                market: json_column(row, 13)?,
                payout: row.get(14)?,
                voters: row.get(15)?,
                transaction_id: row.get(16)?,
            })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}
