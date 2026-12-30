//! Helpers for building and reading the `JsonValue` result tree (ordered objects).

use crate::json::JsonValue;

/// Build an insertion-ordered JSON object.
pub fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

/// Append a key to an existing object (Python `d["key"] = value`).
pub fn set_field(value: &mut JsonValue, key: &str, field: JsonValue) {
    if let JsonValue::Object(entries) = value {
        entries.push((key.to_string(), field));
    }
}

/// `value[key]` for an object.
pub fn field<'a>(value: &'a JsonValue, key: &str) -> &'a JsonValue {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing key {}", key))
}

/// Optional float: `None` for JSON null, `Some` for Int/Float.
pub fn f_opt(value: &JsonValue) -> Option<f64> {
    match value {
        JsonValue::Int(v) => Some(*v as f64),
        JsonValue::Float(v) => Some(*v),
        JsonValue::Null => None,
        _ => None,
    }
}

/// Required float (null → 0.0 is never wanted; callers use f_opt when nullable).
pub fn f_req(value: &JsonValue) -> f64 {
    f_opt(value).unwrap_or_else(|| panic!("expected number, got {:?}", value))
}

pub fn i_req(value: &JsonValue) -> i64 {
    match value {
        JsonValue::Int(v) => *v,
        JsonValue::Float(v) => *v as i64,
        _ => panic!("expected integer, got {:?}", value),
    }
}

pub fn s_req(value: &JsonValue) -> &str {
    match value {
        JsonValue::Str(s) => s,
        JsonValue::Null => "",
        _ => panic!("expected string, got {:?}", value),
    }
}

/// Python truthiness for optional booleans (`if d.get("significant"):`).
pub fn truthy(value: &JsonValue) -> bool {
    match value {
        JsonValue::Null => false,
        JsonValue::Bool(b) => *b,
        JsonValue::Str(s) => !s.is_empty(),
        JsonValue::Int(i) => *i != 0,
        JsonValue::Float(f) => *f != 0.0,
        JsonValue::BigInt(d) => d != "0",
        JsonValue::Array(a) => !a.is_empty(),
        JsonValue::Object(o) => !o.is_empty(),
    }
}

pub fn b_req(value: &JsonValue) -> bool {
    match value {
        JsonValue::Bool(b) => *b,
        _ => panic!("expected bool, got {:?}", value),
    }
}
