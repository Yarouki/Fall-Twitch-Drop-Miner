//! Schema migrations, applied in order and tracked in `PRAGMA user_version`.
//!
//! Rule: a migration that shipped is never edited; a schema change is a new entry at the end.
//! Times are stored as RFC 3339 UTC text with nine fractional digits
//! (`SecondsFormat::Nanos`, `Z`), so text order is time order.

use fall_model::{FallError, Result};
use rusqlite::Connection;

use crate::convert::sql_error;

/// Every migration, oldest first. `user_version` equals the number applied.
pub const MIGRATIONS: &[&str] = &[
    // 1: initial schema.
    r#"
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL              -- JSON-encoded value; `device_id` lives here too
);

CREATE TABLE token (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    ciphertext BLOB NOT NULL,        -- DPAPI CryptProtectData output, current-user scope
    updated_at TEXT NOT NULL
);

CREATE TABLE claims (
    drop_id     TEXT PRIMARY KEY,
    drop_name   TEXT NOT NULL,
    campaign_id TEXT NOT NULL,
    game        TEXT NOT NULL,
    rewards     TEXT NOT NULL,
    claimed_at  TEXT NOT NULL
);
CREATE INDEX claims_claimed_at ON claims (claimed_at);

CREATE TABLE predictions (
    event_id       TEXT PRIMARY KEY,
    channel_id     TEXT NOT NULL,
    channel_login  TEXT NOT NULL,
    title          TEXT NOT NULL,
    strategy       TEXT NOT NULL,
    outcome_id     TEXT NOT NULL,
    outcome_title  TEXT NOT NULL,
    points_bet     INTEGER NOT NULL,
    result         TEXT NOT NULL,    -- PENDING, WIN, LOSE, REFUNDED, UNKNOWN
    points_won     INTEGER NOT NULL DEFAULT 0,
    placed_at      TEXT NOT NULL,
    settled_at     TEXT,
    diagnostics    TEXT NOT NULL,    -- JSON BetDiagnostics
    market         TEXT NOT NULL,    -- JSON MarketEntry[]
    payout         REAL NOT NULL,
    voters         INTEGER NOT NULL,
    transaction_id TEXT NOT NULL
);
CREATE INDEX predictions_placed_at ON predictions (placed_at);

CREATE TABLE channel_balances (
    channel_id   TEXT PRIMARY KEY,
    login        TEXT NOT NULL,
    display_name TEXT NOT NULL,
    balance      INTEGER NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE balance_history (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id TEXT NOT NULL,
    at         TEXT NOT NULL,
    balance    INTEGER NOT NULL
);
CREATE INDEX balance_history_channel_at ON balance_history (channel_id, at);

CREATE TABLE points_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id  TEXT NOT NULL,
    login       TEXT NOT NULL,
    at          TEXT NOT NULL,
    points      INTEGER NOT NULL,
    reason_code TEXT NOT NULL
);
CREATE INDEX points_events_at ON points_events (at);
"#,
    // 2: a stop lasts for one run now, so the stop flag an older version stored goes.
    r#"
DELETE FROM settings WHERE key = 'stopped';
"#,
    // 3: the rows of settings that no longer exist go; a claim keeps its picture; watch time.
    r#"
DELETE FROM settings WHERE key IN
    ('proxy', 'available_drops_check', 'points.claim_moments', 'refresh_interval', 'connection_quality');

ALTER TABLE claims ADD COLUMN image_url TEXT NOT NULL DEFAULT '';

CREATE TABLE watch_time (
    day     TEXT NOT NULL,           -- local date, YYYY-MM-DD
    game    TEXT NOT NULL,
    seconds INTEGER NOT NULL,
    PRIMARY KEY (day, game)
);
"#,
];

/// Applies every migration above `user_version` inside one transaction each, then sets
/// `user_version`. A database newer than this build is refused with `FallError::Store`.
pub fn migrate(connection: &mut Connection) -> Result<()> {
    let known = MIGRATIONS.len();
    let applied: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0)).map_err(sql_error)?;
    let applied = usize::try_from(applied).unwrap_or(usize::MAX);
    if applied > known {
        return Err(FallError::Store(format!(
            "the database was written by a newer version of Fall (schema {applied}, this build knows {known})"
        )));
    }
    if holds_proxy(connection, applied)? {
        erase_proxy(connection)?;
    }
    for (index, script) in MIGRATIONS.iter().enumerate().skip(applied) {
        // The script and the version bump commit together, so a crash never leaves a
        // half-applied migration behind.
        let transaction = connection.transaction().map_err(sql_error)?;
        transaction.execute_batch(script).map_err(sql_error)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1).map_err(sql_error)?;
        transaction.commit().map_err(sql_error)?;
    }
    Ok(())
}

/// Removes the bytes of the old proxy setting, which could hold a password, from every database
/// file. `secure_delete` zeroes them in the new copy of the page, but that copy sits in the
/// write-ahead log and the old one in the database file. Folding the log into the file and
/// emptying it removes both. The row itself stays until migration 3, so a start that ends in
/// between does this again.
fn erase_proxy(connection: &Connection) -> Result<()> {
    connection.execute("UPDATE settings SET value = '\"\"' WHERE key = 'proxy'", []).map_err(sql_error)?;
    let blocked: i64 =
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0)).map_err(sql_error)?;
    if blocked != 0 {
        // SQLite reports this in the answer and not as an error. Going on would delete the row
        // and with it the reason to try again.
        return Err(FallError::Store(
            "another program has Fall's database open, close it and start Fall again".to_owned(),
        ));
    }
    Ok(())
}

/// Whether migration 3 is about to delete a proxy row. A new database has no settings table yet.
fn holds_proxy(connection: &Connection, applied: usize) -> Result<bool> {
    if applied == 0 || applied >= 3 {
        return Ok(false);
    }
    connection
        .query_row("SELECT EXISTS (SELECT 1 FROM settings WHERE key = 'proxy')", [], |row| row.get(0))
        .map_err(sql_error)
}
