//! Watch time by local day and game.

use chrono::NaiveDate;
use fall_model::Result;
use fall_model::store::WatchTime;
use rusqlite::{Connection, params};

use crate::convert::{day_column, day_text, optional_day_column, sql_error};

/// Adds the row's seconds to what its day and game already hold.
pub fn add(connection: &mut Connection, row: &WatchTime) -> Result<()> {
    connection
        .execute(
            "INSERT INTO watch_time (day, game, seconds) VALUES (?1, ?2, ?3)
             ON CONFLICT(day, game) DO UPDATE SET seconds = seconds + excluded.seconds",
            params![day_text(row.day), row.game, row.seconds],
        )
        .map_err(sql_error)?;
    Ok(())
}

/// Every day from `from` on, oldest first, then by game.
pub fn since(connection: &Connection, from: NaiveDate) -> Result<Vec<WatchTime>> {
    let mut statement = connection
        .prepare("SELECT day, game, seconds FROM watch_time WHERE day >= ?1 ORDER BY day, game")
        .map_err(sql_error)?;
    let rows = statement
        .query_map([day_text(from)], |row| {
            Ok(WatchTime { day: day_column(row, 0)?, game: row.get(1)?, seconds: row.get(2)? })
        })
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

/// The oldest day with watch time.
pub fn first_day(connection: &Connection) -> Result<Option<NaiveDate>> {
    connection.query_row("SELECT MIN(day) FROM watch_time", [], |row| optional_day_column(row, 0)).map_err(sql_error)
}
