// The name is the expression child of this call, ahead of the delimiters.
use super::super::contract::{
    Expected, StaticCallExpectedRow, expected_rows, file, name, node, span,
};

/// The source span belongs to the callee, the occurrence belongs to the call.
pub(super) fn expected() -> Expected {
    expected_rows(&[StaticCallExpectedRow {
        occurrence: node(2),
        owner: node(0),
        target: name("f"),
        file: file("callee_category/input.py"),
        span: span((1, 1), (1, 2)),
    }])
}
