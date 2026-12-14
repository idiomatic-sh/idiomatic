// The variable type resolves to the only top-level type declaration.
use super::super::contract::{
    Expected, ResolvesExpectedRow, expected_rows, file, name, node, span,
};

/// Independently specified Go syntax IDs, names and half-open source spans.
const ROWS: &[ResolvesExpectedRow] = &[ResolvesExpectedRow {
    occurrence: node(26),
    owner: node(0),
    name: name("T"),
    definition: node(9),
    span: span((5, 7), (5, 8)),
    file: file("spec_lookup/input.go"),
}];

/// Decode the typed reference rows.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
