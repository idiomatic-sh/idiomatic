// An interface declares one method with no result or parameter fields.
use super::super::contract::{DefinesExpectedRow, Expected, expected_rows, file, name, node, span};

/// Independently specified Go syntax IDs, names and half-open source spans.
const ROWS: &[DefinesExpectedRow] = &[
    DefinesExpectedRow {
        id: node(9),
        kind: name("interface"),
        refinement: name("interface"),
        name: name("Shape"),
        owner: node(0),
        span: span((3, 6), (3, 11)),
        file: file("fields/input.go"),
    },
    DefinesExpectedRow {
        id: node(19),
        kind: name("method"),
        refinement: name("interface-method"),
        name: name("Area"),
        owner: node(9),
        span: span((4, 2), (4, 6)),
        file: file("fields/input.go"),
    },
];

/// Decode the typed reference rows.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
