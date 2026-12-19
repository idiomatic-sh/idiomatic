// The declaration at the root has one name, alloc, at columns 14 through 18.
use super::super::contract::{DefinesExpectedRow, Expected, expected_rows, file, name, node, span};

/// An external crate is an import, with Rust's more specific refinement.
const ROWS: &[DefinesExpectedRow] = &[DefinesExpectedRow {
    id: node(1),
    kind: name("import"),
    refinement: name("extern-crate"),
    name: name("alloc"),
    owner: node(0),
    file: file("extern_crate/input.rs"),
    span: span((1, 14), (1, 19)),
}];

/// The one declaration emitted for the captured file.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
