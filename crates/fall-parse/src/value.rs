//! Lenient readers for JSON values Twitch sends in more than one spelling.

use serde_json::Value;

/// A number, or a string holding a number, as `i64`. Anything else is 0.
pub fn int_of(value: &Value) -> i64 {
    match value {
        // A fraction is cut off, not rounded, so 30.9 minutes is 30.
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|float| float as i64)).unwrap_or(0),
        Value::String(text) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// A string, or a number written as text, with surrounding quotes stripped. Anything else
/// is empty.
pub fn flex_id(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim_matches('"').to_owned(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

/// The string at `key`, or empty when missing or not a string.
pub fn text(object: &Value, key: &str) -> String {
    object.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// The bool at `key`, or false.
pub fn flag(object: &Value, key: &str) -> bool {
    object.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// The entries of the list at `key` that are objects.
pub(crate) fn objects<'a>(object: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    object.get(key).and_then(Value::as_array).into_iter().flatten().filter(|entry| entry.is_object())
}

/// The object reached by following `path` through nested objects.
pub(crate) fn object_at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(value, |current, key| current.get(key)).filter(|found| found.is_object())
}
