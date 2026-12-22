//! Merging the three campaign sources: the inventory, the dashboard and the detail answers.

use serde_json::{Map, Value};

/// Adds keys of `extra` missing from `base` and recurses into nested objects only. Lists are
/// never merged: the first source that has one wins.
pub fn merge_maps(base: &mut Map<String, Value>, extra: &Map<String, Value>) {
    for (key, value) in extra {
        match (base.get_mut(key), value) {
            (None, _) => {
                base.insert(key.clone(), value.clone());
            }
            (Some(Value::Object(nested)), Value::Object(extra_nested)) => merge_maps(nested, extra_nested),
            // A value already in the base wins, a null or a list included.
            (Some(_), _) => {}
        }
    }
}
