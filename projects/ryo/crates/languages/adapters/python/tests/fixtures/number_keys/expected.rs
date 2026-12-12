// One integer and one exactly equal float must share the last occurrence as representative.
use super::super::contract::{ConstantKeyExpectedRow, Expected, expected_rows, file, node, span};

/// Both source occurrences keep distinct positions and the same key.
pub(super) fn expected() -> Expected {
    expected_rows(&[
        ConstantKeyExpectedRow {
            id: node(2),
            key: node(6),
            file: file("number_keys/input.py"),
            span: span((1, 1), (1, 2)),
        },
        ConstantKeyExpectedRow {
            id: node(6),
            key: node(6),
            file: file("number_keys/input.py"),
            span: span((2, 1), (2, 4)),
        },
    ])
}
