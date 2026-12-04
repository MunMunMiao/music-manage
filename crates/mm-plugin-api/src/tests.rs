use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state::try_encode_state;
use crate::{decode_state, encode_state, track_set_key};

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Probe {
    x: i32,
}

#[test]
fn decode_state_falls_back_to_default_on_bad_json() {
    assert_eq!(
        decode_state::<Probe>(&json!({"x": "nope"})),
        Probe::default()
    );
}

#[test]
fn decode_empty_tab_state_uses_default() {
    assert_eq!(decode_state::<Probe>(&Value::Null), Probe::default());
}

#[test]
fn encode_then_decode_roundtrips() {
    let probe = Probe { x: 7 };
    let state = encode_state(&probe);
    assert_eq!(state, json!({"x": 7}));
    assert_eq!(decode_state::<Probe>(&state), probe);
}

#[test]
fn encode_distinguishes_failure_from_intentional_null() {
    let invalid = BTreeMap::from([((1, 2), "value")]);
    assert_eq!(try_encode_state(&invalid), None);
    assert_eq!(encode_state(&invalid), Value::Null);
    assert_eq!(try_encode_state(&()), Some(Value::Null));
}

#[test]
fn track_set_key_ignores_order_and_duplicates() {
    assert_eq!(track_set_key(&[3, 1, 3]), track_set_key(&[1, 3]));
    assert_eq!(track_set_key(&[3, 1, 3]), [1, 3]);
}
