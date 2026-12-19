// One named function follows the package clause and intervening whitespace.
use super::super::contract::{
    Expected, FunctionExpectedRow, expected_rows, file, name, node, span,
};

/// Independently specified Go syntax IDs, names and half-open source spans.
const ROWS: &[FunctionExpectedRow] = &[FunctionExpectedRow {
    id: node(6),
    name: name("f"),
    span: span((3, 1), (3, 12)),
    file: file("signature_lookup/input.go"),
}];

/// Decode the typed reference rows.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
