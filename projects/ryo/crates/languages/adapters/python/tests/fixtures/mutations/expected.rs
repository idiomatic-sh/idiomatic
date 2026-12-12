// A loop can carry the later assignment back to this read.

use super::super::contract::{
    BindingReadExpectedRow, Expected, expected_rows, file, name, node, number, span,
};

/// Independently specified complete rows for this input.
pub(super) fn expected() -> Expected {
    expected_rows(&[BindingReadExpectedRow {
        reference: node(10),
        name: name("value"),
        scope: node(0),
        phase: node(0),
        context: name("value"),
        state: name("uncertain"),
        since_major: number(0),
        since_minor: number(0),
        file: file("mutations/input.py"),
        span: span((2, 5), (2, 10)),
    }])
}
