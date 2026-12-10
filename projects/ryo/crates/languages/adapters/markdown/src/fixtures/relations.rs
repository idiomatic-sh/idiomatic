//! The rows each relation read from trees must give for its fixture, one module for each relation.

use super::contract::{Expected, Unfilled, Unshown, Why};

mod comment;
mod defines;
mod prose;
mod reference;
mod scope;
mod semantic_child;
mod semantic_syntax;
mod source_location;
mod string_literal;
mod syntax_child;
mod syntax_error;
mod syntax_tree;

/// The rows of every relation.
pub(super) fn expected() -> Vec<Expected> {
    vec![
        comment::expected(),
        defines::expected(),
        prose::expected(),
        reference::expected(),
        scope::expected(),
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
                "Markdown's comments are HTML comments, `<!-- -->`, with no convention that makes one documentation",
            ),
        },
        Unfilled {
            relation: "string_literal",
            column: "import",
            unshown: Unshown::Word("true"),
            reason: Why(
                "a Markdown code block or inline code loads no code: no string of a document is an import specifier",
            ),
        },
    ];
    found.extend(words(
        "defines",
        "kind",
        &[
            "function",
            "method",
            "class",
            "struct",
            "enum",
            "enum-member",
            "trait",
            "interface",
            "type",
            "type-alias",
            "type-parameter",
            "namespace",
            "package",
            "import",
            "variable",
            "constant",
            "parameter",
            "property",
            "macro",
            "implementation",
        ],
        "a Markdown document defines only its sections, by their headings, and the labels its link reference definitions name",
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
