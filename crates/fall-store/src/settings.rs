//! Settings rows: one key per field, JSON values. A value that fails to decode keeps the
//! default; a bool is also read from spellings such as `1`, `t` or `TRUE`.
//!
//! The keys are the serde field names of `Settings` and `PointsSettings`, so a field added to
//! the model is stored without a change here. A row of a setting that no longer exists is
//! ignored.

use std::collections::HashMap;

use fall_model::{FallError, PointsSettings, Result, Settings};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::convert::sql_error;

/// Settings key of the device ID.
pub const DEVICE_ID_KEY: &str = "device_id";
/// Prefix of points settings keys, so the two records never collide.
pub const POINTS_KEY_PREFIX: &str = "points.";

const UPSERT: &str =
    "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value";

pub fn load(connection: &Connection) -> Result<Settings> {
    Ok(decode_record(&rows(connection)?, ""))
}

pub fn save(connection: &mut Connection, settings: &Settings) -> Result<()> {
    save_record(connection, settings, "")
}

pub fn load_points(connection: &Connection) -> Result<PointsSettings> {
    Ok(decode_record(&rows(connection)?, POINTS_KEY_PREFIX))
}

pub fn save_points(connection: &mut Connection, settings: &PointsSettings) -> Result<()> {
    save_record(connection, settings, POINTS_KEY_PREFIX)
}

/// The device ID, minted as UUID v4 and stored on first use.
pub fn device_id(connection: &mut Connection) -> Result<String> {
    let stored: Option<String> = connection
        .query_row("SELECT value FROM settings WHERE key = ?1", [DEVICE_ID_KEY], |row| row.get(0))
        .optional()
        .map_err(sql_error)?;
    // A stored ID counts only when it decodes to a non-empty string; otherwise a new one is
    // minted, so a broken row cannot leave Fall without an ID.
    if let Some(id) = stored.and_then(|raw| serde_json::from_str::<String>(&raw).ok()).filter(|id| !id.is_empty()) {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().hyphenated().to_string();
    connection.execute(UPSERT, params![DEVICE_ID_KEY, Value::String(id.clone()).to_string()]).map_err(sql_error)?;
    Ok(id)
}

fn rows(connection: &Connection) -> Result<HashMap<String, String>> {
    let mut statement = connection.prepare("SELECT key, value FROM settings").map_err(sql_error)?;
    let rows =
        statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn save_record<T: Serialize>(connection: &mut Connection, record: &T, prefix: &str) -> Result<()> {
    let fields = fields_of(record)?;
    let transaction = connection.transaction().map_err(sql_error)?;
    for (field, value) in &fields {
        let key = format!("{prefix}{field}");
        transaction.execute(UPSERT, params![key, value.to_string()]).map_err(sql_error)?;
    }
    transaction.commit().map_err(sql_error)
}

/// Starts from the defaults and takes each stored field that decodes into its type. A field
/// that does not decode keeps its default and leaves the other fields alone.
fn decode_record<T: Serialize + DeserializeOwned + Default>(rows: &HashMap<String, String>, prefix: &str) -> T {
    let defaults = T::default();
    let Ok(mut fields) = fields_of(&defaults) else {
        return defaults;
    };
    let names: Vec<String> = fields.keys().cloned().collect();
    for name in names {
        let Some(raw) = rows.get(&format!("{prefix}{name}")) else {
            continue;
        };
        let Some(previous) = fields.get(&name).cloned() else {
            continue;
        };
        let Some(candidate) = decode_value(raw, &previous) else {
            continue;
        };
        fields.insert(name.clone(), candidate);
        // Deserializing the whole record is the type check for this one field: a number out
        // of range or an unknown enum name fails here and the default comes back.
        if serde_json::from_value::<T>(Value::Object(fields.clone())).is_err() {
            fields.insert(name, previous);
        }
    }
    serde_json::from_value(Value::Object(fields)).unwrap_or(defaults)
}

/// A stored text as a JSON value of the default's kind. A bool may be spelled in more ways
/// than JSON allows, every other kind is JSON.
fn decode_value(raw: &str, default: &Value) -> Option<Value> {
    if default.is_boolean() { parse_bool(raw).map(Value::Bool) } else { serde_json::from_str(raw).ok() }
}

/// A bool from trimmed text. A spelling not listed here is `None`, never `false`.
fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim() {
        "1" | "t" | "T" | "TRUE" | "true" | "True" => Some(true),
        "0" | "f" | "F" | "FALSE" | "false" | "False" => Some(false),
        _ => None,
    }
}

fn fields_of<T: Serialize>(record: &T) -> Result<Map<String, Value>> {
    match serde_json::to_value(record) {
        Ok(Value::Object(fields)) => Ok(fields),
        _ => Err(FallError::Store("the settings could not be encoded".to_owned())),
    }
}
