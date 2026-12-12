// One zero-padded decimal field in the enclosing f-string.
use super::super::contract::{
    Expected, FormatSpecificationExpectedRow, expected_rows, file, name, node, number, span,
};
/// Independently specified complete decoded rows.
pub(super) fn expected() -> Expected {
    expected_rows(&[
        FormatSpecificationExpectedRow {
            id: node(2),
            ordinal: number(0),
            parent_ordinal: number(-1),
            origin: node(10),
            source_kind: name("fstring"),
            value: name("08d"),
            outcome: name("recognized"),
            invalid_type: name(""),
            selector: name(""),
            conversion: name(""),
            file: file("format_specs/input.py"),
            span: span((1, 10), (1, 13)),
        },
    ])
}
