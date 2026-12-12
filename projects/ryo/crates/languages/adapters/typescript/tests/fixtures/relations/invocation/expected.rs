// Program -> expression statement -> call, with a spelled identifier and two delimiters.
use super::super::contract::{
    Expected, SyntaxChildExpectedRow, expected_rows, file, name, node, number,
};

/// Child edges in parent and ordinal order.
const ROWS: &[SyntaxChildExpectedRow] = &[
    SyntaxChildExpectedRow {
        parent: node(0),
        child: node(1),
        ordinal: number(0),
        field: name("body"),
        file: file("invocation/input.ts"),
    },
    SyntaxChildExpectedRow {
        parent: node(1),
        child: node(2),
        ordinal: number(0),
        field: name("expression"),
        file: file("invocation/input.ts"),
    },
    SyntaxChildExpectedRow {
        parent: node(2),
        child: node(3),
        ordinal: number(0),
        field: name("callee"),
        file: file("invocation/input.ts"),
    },
    SyntaxChildExpectedRow {
        parent: node(2),
        child: node(5),
        ordinal: number(1),
        field: name("none"),
        file: file("invocation/input.ts"),
    },
    SyntaxChildExpectedRow {
        parent: node(2),
        child: node(6),
        ordinal: number(2),
        field: name("none"),
        file: file("invocation/input.ts"),
    },
    SyntaxChildExpectedRow {
        parent: node(3),
        child: node(4),
        ordinal: number(0),
        field: name("none"),
        file: file("invocation/input.ts"),
    },
];

/// Exact child roles, including the call's punctuation.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
