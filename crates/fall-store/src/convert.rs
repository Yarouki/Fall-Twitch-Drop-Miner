//! Conversions shared by the table modules: error texts, stored times and days, and enum wire
//! names.

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use fall_model::FallError;
use rusqlite::Row;
use rusqlite::types::Type;
use serde::Serialize;
use serde::de::DeserializeOwned;

const DAY_FORMAT: &str = "%Y-%m-%d";

/// A rusqlite error as a store error. Not for errors from opening the file: rusqlite puts the
/// path into those, so [`open_error`] handles them.
pub(crate) fn sql_error(error: rusqlite::Error) -> FallError {
    FallError::Store(error.to_string())
}

/// An error from opening the database file. Only the SQLite code is kept, because rusqlite
/// appends the file path, and the path holds the Windows user name.
pub(crate) fn open_error(error: rusqlite::Error) -> FallError {
    let reason = match &error {
        rusqlite::Error::SqliteFailure(code, _) => code.to_string(),
        _ => "the file could not be opened".to_owned(),
    };
    FallError::Store(format!("the database file could not be opened ({reason})"))
}

/// A file system error as a store error. `io::Error` text names no path.
pub(crate) fn io_error(what: &str, error: &std::io::Error) -> FallError {
    FallError::Store(format!("{what}: {error}"))
}

/// RFC 3339 UTC with nine fractional digits and `Z`. Every stored time has the same length,
/// so text order is time order.
pub(crate) fn time_text(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Nanos, true)
}

/// Reads a time column written by [`time_text`].
pub(crate) fn time_column(row: &Row<'_>, index: usize) -> rusqlite::Result<DateTime<Utc>> {
    let text: String = row.get(index)?;
    parse_time(&text).map_err(|error| conversion_error(index, error))
}

/// Reads an optional time column written by [`time_text`].
pub(crate) fn optional_time_column(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    let text: Option<String> = row.get(index)?;
    text.map(|text| parse_time(&text).map_err(|error| conversion_error(index, error))).transpose()
}

pub(crate) fn parse_time(text: &str) -> Result<DateTime<Utc>, chrono::ParseError> {
    DateTime::parse_from_rfc3339(text).map(|time| time.with_timezone(&Utc))
}

/// A local day as `YYYY-MM-DD`, so text order is day order.
pub(crate) fn day_text(day: NaiveDate) -> String {
    day.format(DAY_FORMAT).to_string()
}

/// Reads a day column written by [`day_text`].
pub(crate) fn day_column(row: &Row<'_>, index: usize) -> rusqlite::Result<NaiveDate> {
    let text: String = row.get(index)?;
    parse_day(&text).map_err(|error| conversion_error(index, error))
}

/// Reads an optional day column written by [`day_text`].
pub(crate) fn optional_day_column(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<NaiveDate>> {
    let text: Option<String> = row.get(index)?;
    text.map(|text| parse_day(&text).map_err(|error| conversion_error(index, error))).transpose()
}

fn parse_day(text: &str) -> Result<NaiveDate, chrono::ParseError> {
    NaiveDate::parse_from_str(text, DAY_FORMAT)
}

/// Reads a JSON text column.
pub(crate) fn json_column<T: DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    serde_json::from_str(&text).map_err(|error| conversion_error(index, error))
}

/// Reads a column holding an enum's wire name, as [`wire_name`] wrote it.
pub(crate) fn wire_column<T: DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    serde_json::from_value(serde_json::Value::String(text)).map_err(|error| conversion_error(index, error))
}

/// The wire name of a unit enum such as `BetResult` (`"PENDING"`). The names come from the
/// model's serde attributes, so the store keeps no second list of them.
pub(crate) fn wire_name<T: Serialize>(value: &T) -> fall_model::Result<String> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => Ok(name),
        _ => Err(FallError::Store("a value has no text form to store".to_owned())),
    }
}

/// JSON text of a value for a JSON column.
pub(crate) fn json_text<T: Serialize>(value: &T) -> fall_model::Result<String> {
    serde_json::to_string(value).map_err(|error| FallError::Store(format!("a value could not be encoded: {error}")))
}

/// A column that does not decode. The inner error is dropped on purpose: serde and chrono
/// quote part of the value they could not read, and that text would reach the UI.
fn conversion_error<E>(index: usize, _error: E) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(UnreadableColumn(index)))
}

#[derive(Debug)]
struct UnreadableColumn(usize);

impl std::fmt::Display for UnreadableColumn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "column {} holds a value Fall cannot read", self.0)
    }
}

impl std::error::Error for UnreadableColumn {}
