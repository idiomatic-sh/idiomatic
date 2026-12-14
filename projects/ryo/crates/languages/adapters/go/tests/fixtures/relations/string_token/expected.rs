// One quoted import path has an import flag and unquoted text.
use super::super::contract::{
    Expected, StringLiteralExpectedRow, expected_rows, file, name, node, span,
};

/// Independently specified Go syntax IDs, names and half-open source spans.
const ROWS: &[StringLiteralExpectedRow] = &[StringLiteralExpectedRow {
    occurrence: node(10),
    owner: node(0),
    value: name("fmt"),
    span: span((3, 8), (3, 13)),
    import: true,
    file: file("string_token/input.go"),
}];

/// Decode the typed reference rows.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
