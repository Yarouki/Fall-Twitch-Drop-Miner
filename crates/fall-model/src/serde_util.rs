//! The serde helper for the UI's JSON rule that an array is never null.

use serde::{Serialize, Serializer};

/// Serializes `None` as `[]`, so the UI never receives a null array.
pub fn none_as_empty_list<T, S>(value: &Option<Vec<T>>, serializer: S) -> Result<S::Ok, S::Error>
where
    T: Serialize,
    S: Serializer,
{
    match value {
        Some(items) => items.serialize(serializer),
        None => Vec::<T>::new().serialize(serializer),
    }
}
