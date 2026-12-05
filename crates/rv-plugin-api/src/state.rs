use std::any::type_name;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

/// Decode a plugin's persisted state, warning and using its default if decoding fails.
pub fn decode_state<T: DeserializeOwned + Default>(value: &Value) -> T {
    if value.is_null() {
        return T::default();
    }
    T::deserialize(value).unwrap_or_else(|_| {
        tracing::warn!(
            state_type = type_name::<T>(),
            "invalid plugin tab state, using defaults"
        );
        T::default()
    })
}

/// Encode plugin state as JSON, warning and returning null if encoding fails.
pub fn encode_state<T: Serialize>(value: &T) -> Value {
    try_encode_state(value).unwrap_or(Value::Null)
}

pub(super) fn try_encode_state<T: Serialize>(value: &T) -> Option<Value> {
    serde_json::to_value(value)
        .inspect_err(|_| {
            tracing::warn!(
                state_type = type_name::<T>(),
                "could not encode plugin tab state"
            );
        })
        .ok()
}

/// Sorted unique track IDs for comparing selections as sets.
pub fn track_set_key(ids: &[i64]) -> Vec<i64> {
    let mut key = ids.to_vec();
    key.sort_unstable();
    key.dedup();
    key
}
