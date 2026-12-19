// The file root encloses itself. No function introduces a nested scope.
use super::super::contract::{Expected, ScopeExpectedRow, expected_rows, file, node, span};

/// Independently specified Go syntax IDs, names and half-open source spans.
const ROWS: &[ScopeExpectedRow] = &[ScopeExpectedRow {
    parent: node(0),
    child: node(0),
    span: span((1, 1), (2, 1)),
    file: file("scope_lookup/input.go"),
}];

/// Decode the typed reference rows.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
