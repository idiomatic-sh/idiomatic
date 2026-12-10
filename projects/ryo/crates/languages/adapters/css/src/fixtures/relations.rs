//! The rows each relation read from trees must give for its fixture, one module for each relation.

use super::contract::{Expected, Unfilled, Unshown, Why};

mod comment;
mod reference;
mod semantic_child;
mod semantic_syntax;
mod source_location;
mod static_import;
mod string_literal;
mod syntax_child;
mod syntax_error;
mod syntax_tree;

/// The rows of every catalog relation read from CSS trees.
pub(super) fn expected() -> Vec<Expected> {
    vec![
        comment::expected(),
        reference::expected(),
        static_import::expected(),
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
    vec![
        Unfilled {
            relation: "comment",
            column: "doc",
            unshown: Unshown::Word("true"),
            reason: Why(
                "CSS Syntax 3 has one kind of comment, `/* */`, and no convention that makes one documentation",
            ),
        },
        Unfilled {
            relation: "static_import",
            column: "binding",
            unshown: Unshown::Filled,
            reason: Why(
                "an `@import` binds no name: CSS Cascade 5 imports a style sheet's rules into the importing one, with nothing named",
            ),
        },
    ]
}
