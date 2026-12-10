//! Every supported HTML relation is held to full typed fixture rows.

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

use crate::fixtures::contract::{Expected, Unfilled, Unshown, Why};

/// The rows of every relation, one entry for each.
pub(super) fn expected() -> Vec<Expected> {
    vec![
        syntax_tree::expected(),
        semantic_syntax::expected(),
        source_location::expected(),
        syntax_child::expected(),
        semantic_child::expected(),
        syntax_error::expected(),
        comment::expected(),
        string_literal::expected(),
        prose::expected(),
        defines::expected(),
        reference::expected(),
        scope::expected(),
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
                "HTML has one kind of comment, `<!-- -->`, and no convention that makes one documentation",
            ),
        },
        Unfilled {
            relation: "string_literal",
            column: "import",
            unshown: Unshown::Word("true"),
            reason: Why(
                "an HTML attribute value is no import specifier: a URL an element loads (`src`, `href`) is a `reference`",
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
        "an HTML document defines only its titled sections and the anchors its `id` and `name` attributes name, which are labels",
    ));
    found
}

/// One declaration for each word of a closed set the language never writes, all for one reason.
fn words(
    relation: &'static str,
    column: &'static str,
    names: &'static [&'static str],
    reason: &'static str,
) -> impl Iterator<Item = Unfilled> {
    names.iter().map(move |word| Unfilled {
        relation,
        column,
        unshown: Unshown::Word(word),
        reason: Why(reason),
    })
}
