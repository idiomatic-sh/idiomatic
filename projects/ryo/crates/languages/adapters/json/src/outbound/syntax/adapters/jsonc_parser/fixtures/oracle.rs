//! Independent JSON value oracle backed by `serde_json`: compares strict JSON member keys and
//! string literals against emitted rows without naming anything of the adapter or its tree.

use crate::fixtures::contract::{Cell, OracleRows};
use ryo_language::Relation;
use serde_json::Value;

/// Collects every object member key and every non-key string value from a `serde_json::Value`.
fn collect_values(value: &Value, keys: &mut Vec<String>, strings: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                keys.push(key.clone());
                collect_values(inner, keys, strings);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_values(item, keys, strings);
            }
        }
        Value::String(text) => strings.push(text.clone()),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Extracts a `Cell::Name` text at `column` from a decoded row.
fn name_at(row: &[Cell], column: usize) -> String {
    match row.get(column) {
        Some(Cell::Name(text)) => text.clone(),
        _ => String::new(),
    }
}

/// Compares `serde_json`'s independent parse of `text` against emitted `entry` and
/// `string_literal` rows, returning any differences.
#[must_use = "returns any discrepancies between serde_json and emitted rows"]
pub(crate) fn oracle(text: &str, rows: &OracleRows) -> Vec<String> {
    let Ok(parsed) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut expected_keys = Vec::new();
    let mut expected_strings = Vec::new();
    collect_values(&parsed, &mut expected_keys, &mut expected_strings);
    expected_keys.sort();
    expected_strings.sort();

    let mut actual_keys: Vec<String> = rows
        .of(Relation::Entry)
        .iter()
        .map(|row| name_at(row, 1))
        .collect();
    actual_keys.sort();

    let mut actual_strings: Vec<String> = rows
        .of(Relation::StringLiteral)
        .iter()
        .map(|row| name_at(row, 2))
        .collect();
    actual_strings.sort();

    let mut diffs = Vec::new();
    if expected_keys != actual_keys {
        diffs.push(format!(
            "entry keys mismatch: serde_json has {expected_keys:?}, rows have {actual_keys:?}"
        ));
    }
    if expected_strings != actual_strings {
        diffs.push(format!(
            "string_literal values mismatch: serde_json has {expected_strings:?}, rows have {actual_strings:?}"
        ));
    }
    diffs
}
