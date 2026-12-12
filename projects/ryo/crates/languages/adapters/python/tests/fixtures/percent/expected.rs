// One malformed conversion after a multi-byte scalar, and three fields from a single valid carrier.
use super::super::contract::{
    Expected, FormatFieldExpectedRow, FormatParseExpectedRow, expected_rows, file, name, node,
    number, span,
};

/// The index counts Unicode scalars. The error identifies the unsupported conversion.
pub(super) fn malformed() -> Expected {
    expected_rows(&[FormatParseExpectedRow {
        id: node(2),
        dialect: name("percent-string"),
        representation: name("decoded-string"),
        outcome: name("malformed"),
        error_category: name("unsupported-format-character"),
        error_character: name("n"),
        error_index: number(2),
        positional_consumption: number(0),
        mapping_present: false,
        dynamic_width: false,
        dynamic_precision: false,
        file: file("percent/malformed.py"),
        span: span((1, 1), (1, 7)),
    }])
}

/// An escaped percent consumes no argument or field ordinal.
pub(super) fn fields() -> Expected {
    expected_rows(&[
        FormatFieldExpectedRow {
            id: node(2),
            ordinal: number(0),
            argument_kind: name("mapping"),
            mapping_key: name("key"),
            conversion: name("s"),
            width_mode: name("none"),
            precision_mode: name("none"),
            file: file("percent/fields.py"),
            span: span((1, 1), (1, 22)),
        },
        FormatFieldExpectedRow {
            id: node(2),
            ordinal: number(1),
            argument_kind: name("positional"),
            mapping_key: name(""),
            conversion: name("r"),
            width_mode: name("star"),
            precision_mode: name("star"),
            file: file("percent/fields.py"),
            span: span((1, 1), (1, 22)),
        },
        FormatFieldExpectedRow {
            id: node(2),
            ordinal: number(2),
            argument_kind: name("positional"),
            mapping_key: name(""),
            conversion: name("s"),
            width_mode: name("none"),
            precision_mode: name("none"),
            file: file("percent/fields.py"),
            span: span((1, 1), (1, 22)),
        },
    ])
}
