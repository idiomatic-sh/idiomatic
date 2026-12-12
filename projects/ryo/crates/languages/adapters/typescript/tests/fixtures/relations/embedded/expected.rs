// Expected comments from both script blocks in each host. The commented-out script is inert.
use super::super::contract::{CommentExpectedRow, Expected, expected_rows, file, name, node, span};

/// The rows decoded from the original file coordinates.
const ROWS: &[CommentExpectedRow] = &[
    CommentExpectedRow {
        id: node(2),
        text: name(" module"),
        file: file("embedded/input.svelte"),
        span: span((2, 1), (2, 10)),
        doc: false,
    },
    CommentExpectedRow {
        id: node(4),
        text: name("* Instance. "),
        file: file("embedded/input.svelte"),
        span: span((7, 1), (7, 17)),
        doc: true,
    },
    CommentExpectedRow {
        id: node(2),
        text: name(" options"),
        file: file("embedded/input.vue"),
        span: span((4, 1), (4, 11)),
        doc: false,
    },
    CommentExpectedRow {
        id: node(4),
        text: name("* Setup. "),
        file: file("embedded/input.vue"),
        span: span((7, 1), (7, 14)),
        doc: true,
    },
];

/// Both active blocks must survive the host's extraction.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
