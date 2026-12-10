//! The rows each relation read from trees must give for its fixture, one module for each relation.

use super::contract::{Expected, Unfilled, Unshown, Why};

mod comment;
mod entry;
mod mapping;
mod semantic_child;
mod semantic_syntax;
mod sequence_element;
mod source_location;
mod string_literal;
mod syntax_child;
mod syntax_error;
mod syntax_tree;

/// The rows of every relation.
pub(super) fn expected() -> Vec<Expected> {
    vec![
        comment::expected(),
        entry::expected(),
        mapping::expected(),
        sequence_element::expected(),
        string_literal::expected(),
        syntax_child::expected(),
        semantic_child::expected(),
        syntax_error::expected(),
        syntax_tree::expected(),
        semantic_syntax::expected(),
        source_location::expected(),
    ]
}

/// The columns of the relations the language reads that its fixtures cannot show filled, each with why it never applies.
pub(super) fn unfilled() -> Vec<Unfilled> {
    let mut found = vec![
        Unfilled {
            relation: "comment",
            column: "doc",
            unshown: Unshown::Word("true"),
            reason: Why(
                "TOML has one kind of comment, `#`, and no convention that makes one documentation",
            ),
        },
        Unfilled {
            relation: "string_literal",
            column: "import",
            unshown: Unshown::Word("true"),
            reason: Why("a TOML document loads no code: no string of it is an import specifier"),
        },
        Unfilled {
            relation: "entry",
            column: "kind",
            unshown: Unshown::Word("null"),
            reason: Why("TOML has no value that says there is none"),
        },
    ];
    found.extend(words(
        "sequence_element",
        "kind",
        &["sequence-of-mappings", "null"],
        "an element of a TOML array is a value or a table: no element opens an array of tables, and TOML has no null",
    ));
    found
}

/// One declaration for each word of a closed set the language never writes, all for one reason.
fn words(
    relation: &'static str,
    column: &'static str,
    words: &'static [&'static str],
    reason: &'static str,
) -> impl Iterator<Item = Unfilled> {
    words.iter().map(move |word| Unfilled {
        relation,
        column,
        unshown: Unshown::Word(word),
        reason: Why(reason),
    })
}
