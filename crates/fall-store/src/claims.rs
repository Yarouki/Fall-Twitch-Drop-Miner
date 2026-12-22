//! Claim rows.

use chrono::{DateTime, Utc};
use fall_model::Result;
use fall_model::store::{ClaimCounts, ClaimRecord};
use rusqlite::{Connection, Row, ToSql, params};

use crate::convert::{sql_error, time_column, time_text};

/// The columns [`record`] reads, in its order.
const COLUMNS: &str = "drop_id, drop_name, campaign_id, game, rewards, claimed_at, image_url";

/// `INSERT OR IGNORE`; false when the drop was already there.
pub fn insert(connection: &mut Connection, claim: &ClaimRecord) -> Result<bool> {
    let inserted = connection
        .execute(
            &format!("INSERT OR IGNORE INTO claims ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"),
            params![
                claim.drop_id,
                claim.drop_name,
                claim.campaign_id,
                claim.game,
                claim.rewards,
                time_text(claim.claimed_at),
                claim.image_url
            ],
        )
        .map_err(sql_error)?;
    Ok(inserted == 1)
}

/// Newest first, at most `limit`.
pub fn recent(connection: &Connection, limit: u32) -> Result<Vec<ClaimRecord>> {
    read(connection, "ORDER BY claimed_at DESC, rowid DESC LIMIT ?1", limit)
}

/// Claimed at or after `from`, oldest first.
pub fn since(connection: &Connection, from: DateTime<Utc>) -> Result<Vec<ClaimRecord>> {
    read(connection, "WHERE claimed_at >= ?1 ORDER BY claimed_at, rowid", time_text(from))
}

/// The claims a fixed `clause` with one parameter selects.
fn read(connection: &Connection, clause: &'static str, parameter: impl ToSql) -> Result<Vec<ClaimRecord>> {
    let mut statement = connection.prepare(&format!("SELECT {COLUMNS} FROM claims {clause}")).map_err(sql_error)?;
    let rows = statement.query_map([parameter], record).map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn record(row: &Row<'_>) -> rusqlite::Result<ClaimRecord> {
    Ok(ClaimRecord {
        drop_id: row.get(0)?,
        drop_name: row.get(1)?,
        campaign_id: row.get(2)?,
        game: row.get(3)?,
        rewards: row.get(4)?,
        claimed_at: time_column(row, 5)?,
        image_url: row.get(6)?,
    })
}

pub fn counts(connection: &Connection, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<ClaimCounts> {
    connection
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(claimed_at >= ?1 AND claimed_at < ?2), 0) FROM claims",
            params![time_text(from), time_text(to)],
            |row| Ok(ClaimCounts { total: row.get(0)?, today: row.get(1)? }),
        )
        .map_err(sql_error)
}
