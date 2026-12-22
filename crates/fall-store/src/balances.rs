//! Balances, balance history (at most 1,000 points per channel) and points events.

use chrono::{DateTime, Duration, Utc};
use fall_model::Result;
use fall_model::points::{BalancePoint, BalanceRecord, PointsEventRecord};
use rusqlite::{Connection, OptionalExtension, params};

use crate::convert::{parse_time, sql_error, time_column, time_text};

/// History points kept per channel.
pub const HISTORY_PER_CHANNEL: u32 = 1_000;
/// Smallest gap between two history points of one channel. With [`HISTORY_PER_CHANNEL`]
/// points this covers about three days of watching.
pub const HISTORY_INTERVAL_MINUTES: i64 = 5;
/// Points events older than this, counted back from the event being stored, are deleted.
pub const EVENT_RETENTION_DAYS: i64 = 400;

pub fn record(connection: &mut Connection, balance: &BalanceRecord) -> Result<()> {
    let at = time_text(balance.updated_at);
    let transaction = connection.transaction().map_err(sql_error)?;
    transaction
        .execute(
            "INSERT INTO channel_balances (channel_id, login, display_name, balance, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(channel_id) DO UPDATE SET login = excluded.login, display_name = excluded.display_name,
                 balance = excluded.balance, updated_at = excluded.updated_at",
            params![balance.channel_id, balance.login, balance.display_name, balance.balance, at],
        )
        .map_err(sql_error)?;

    let last_point: Option<String> = transaction
        .query_row(
            "SELECT at FROM balance_history WHERE channel_id = ?1 ORDER BY at DESC, id DESC LIMIT 1",
            [&balance.channel_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql_error)?;
    // An unreadable last point counts as due: refusing would block the channel's history for
    // good, while a new point lets the trim below push the bad row out in time.
    let due = last_point
        .and_then(|text| parse_time(&text).ok())
        .is_none_or(|last| balance.updated_at - last >= Duration::minutes(HISTORY_INTERVAL_MINUTES));
    if due {
        transaction
            .execute(
                "INSERT INTO balance_history (channel_id, at, balance) VALUES (?1, ?2, ?3)",
                params![balance.channel_id, at, balance.balance],
            )
            .map_err(sql_error)?;
        transaction
            .execute(
                "DELETE FROM balance_history WHERE channel_id = ?1 AND id NOT IN
                 (SELECT id FROM balance_history WHERE channel_id = ?1 ORDER BY at DESC, id DESC LIMIT ?2)",
                params![balance.channel_id, HISTORY_PER_CHANNEL],
            )
            .map_err(sql_error)?;
    }
    transaction.commit().map_err(sql_error)
}

pub fn all(connection: &Connection) -> Result<Vec<BalanceRecord>> {
    let mut statement = connection
        .prepare(
            "SELECT channel_id, login, display_name, balance, updated_at FROM channel_balances
             ORDER BY balance DESC, login ASC",
        )
        .map_err(sql_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok(BalanceRecord {
                channel_id: row.get(0)?,
                login: row.get(1)?,
                display_name: row.get(2)?,
                balance: row.get(3)?,
                updated_at: time_column(row, 4)?,
            })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

pub fn history(connection: &Connection, channel_id: &str, since: DateTime<Utc>) -> Result<Vec<BalancePoint>> {
    let mut statement = connection
        .prepare("SELECT at, balance FROM balance_history WHERE channel_id = ?1 AND at >= ?2 ORDER BY at, id")
        .map_err(sql_error)?;
    let rows = statement
        .query_map(params![channel_id, time_text(since)], |row| {
            Ok(BalancePoint { at: time_column(row, 0)?, balance: row.get(1)? })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

/// Stores one event and deletes events older than [`EVENT_RETENTION_DAYS`] before it. The
/// cut-off counts from the event, because the store never reads the clock.
pub fn record_event(connection: &mut Connection, event: &PointsEventRecord) -> Result<()> {
    let transaction = connection.transaction().map_err(sql_error)?;
    transaction
        .execute(
            "INSERT INTO points_events (channel_id, login, at, points, reason_code) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![event.channel_id, event.login, time_text(event.at), event.points, event.reason_code],
        )
        .map_err(sql_error)?;
    transaction
        .execute(
            "DELETE FROM points_events WHERE at < ?1",
            [time_text(event.at - Duration::days(EVENT_RETENTION_DAYS))],
        )
        .map_err(sql_error)?;
    transaction.commit().map_err(sql_error)
}

pub fn events(connection: &Connection, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<PointsEventRecord>> {
    let mut statement = connection
        .prepare(
            "SELECT channel_id, login, at, points, reason_code FROM points_events
             WHERE at >= ?1 AND at < ?2 ORDER BY at, id",
        )
        .map_err(sql_error)?;
    let rows = statement
        .query_map(params![time_text(from), time_text(to)], |row| {
            Ok(PointsEventRecord {
                channel_id: row.get(0)?,
                login: row.get(1)?,
                at: time_column(row, 2)?,
                points: row.get(3)?,
                reason_code: row.get(4)?,
            })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}
