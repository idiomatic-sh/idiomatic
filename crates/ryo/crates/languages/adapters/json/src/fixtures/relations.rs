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

/// The rows of every catalog relation read from JSON syntax trees.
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

/// The columns of the relations the language reads that its fixtures cannot show filled, each with
/// why it never applies.
pub(super) fn unfilled() -> Vec<Unfilled> {
    let mut found = vec![
        Unfilled {
            relation: "comment",
            column: "doc",
            unshown: Unshown::Word("true"),
            reason: Why(
                "JSON with comments has `//` and `/* */` comments and no convention that makes one documentation",
            ),
        },
        Unfilled {
            relation: "string_literal",
            column: "import",
            unshown: Unshown::Word("true"),
            reason: Why("a JSON document loads no code: no string of it is an import specifier"),
        },
    ];
    for relation in ["entry", "sequence_element"] {
        found.push(Unfilled {
            relation,
            column: "datetime",
            unshown: Unshown::Filled,
            reason: Why("RFC 8259 has no date-time value: a date is a string"),
        });
    }
    found.extend(words(
        "mapping",
        "kind",
        &["implicit", "dotted"],
        "a JSON object is written whole, as `{}`: no key is dotted and no object is implied by a longer one",
    ));
    found.extend(words(
        "entry",
        "kind",
        &["datetime", "mapping", "sequence-of-mappings"],
        "RFC 8259 has no date-time value, and an object or an array a key holds is written inline, never opened by a header",
    ));
    found.extend(words(
        "sequence_element",
        "kind",
        &["datetime", "mapping", "sequence-of-mappings"],
        "RFC 8259 has no date-time value, and an object or an array an element holds is written inline, never opened by a header",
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
