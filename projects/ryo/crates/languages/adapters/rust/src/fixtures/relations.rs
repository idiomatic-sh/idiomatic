//! The rows each relation read from trees must give for its fixture, one module for each relation.

use super::contract::{Expected, Unfilled, Unshown, Why};

mod annotates;
mod assigns;
mod attribute_path;
mod call_argument;
mod comment;
mod decorates;
mod defines;
mod expression_shape;
mod extern_crate;
mod function;
mod inherits;
mod mention;
mod numeric_literal;
mod parameter;
mod reference;
mod resolves;
mod scope;
mod semantic_child;
mod semantic_syntax;
mod source_location;
mod static_call;
mod static_import;
mod string_literal;
mod syntax_child;
mod syntax_error;
mod syntax_tree;
mod visibility;

/// Additional inputs for a refinement of `defines` and the named `mention` relation.
pub(super) fn additional(folder: &str) -> Option<Expected> {
    match folder {
        "extern_crate" => Some(extern_crate::expected()),
        "mention" => Some(mention::expected()),
        _ => None,
    }
}

/// The rows of every catalog relation read from syntax trees.
pub(super) fn expected() -> Vec<Expected> {
    vec![
        annotates::expected(),
        assigns::expected(),
        attribute_path::expected(),
        call_argument::expected(),
        comment::expected(),
        decorates::expected(),
        defines::expected(),
        expression_shape::expected(),
        function::expected(),
        inherits::expected(),
        numeric_literal::expected(),
        parameter::expected(),
        reference::expected(),
        resolves::expected(),
        scope::expected(),
        static_call::expected(),
        static_import::expected(),
        string_literal::expected(),
        syntax_child::expected(),
        semantic_child::expected(),
        syntax_error::expected(),
        syntax_tree::expected(),
        semantic_syntax::expected(),
        source_location::expected(),
        visibility::expected(),
    ]
}

/// The columns of the relations the language reads that its fixtures cannot show filled, each with why it never applies.
pub(crate) fn unfilled() -> Vec<Unfilled> {
    let mut found = vec![
        Unfilled {
            relation: "defines",
            column: "kind",
            unshown: Unshown::Word("parameter"),
            reason: Why("a function's parameters are the rows of `parameter`, not of `defines`"),
        },
        Unfilled {
            relation: "package_dependency",
            column: "interpreter",
            unshown: Unshown::Filled,
            reason: Why(
                "a Cargo dependency names no version of Rust: `rust-version` is the package's own (the Cargo Book, \"The `rust-version` field\")",
            ),
        },
    ];
    found.extend(words(
        "defines",
        "kind",
        &["class", "interface", "type", "package", "section"],
        "the Rust Reference has no class, interface, package or section item, and every type item is a struct, an enum, a union or an alias, which have their own kinds",
    ));
    found.extend(words(
        "parameter",
        "kind",
        &["positional-or-keyword", "keyword-only", "variadic-keyword"],
        "Rust passes every argument by position: the Rust Reference has no keyword argument",
    ));
    found.extend(words(
        "parameter",
        "kind",
        &["result"],
        "a Rust function's result is a type, never a named parameter",
    ));
    found.extend(words(
        "package_dependency",
        "kind",
        &["peer"],
        "Cargo has no peer dependency",
    ));
    found.extend(words(
        "package_dependency",
        "origin",
        &["url", "workspace"],
        "Cargo takes a package from a registry, a `path` or a `git` repository only; `workspace = true` inherits the origin of the workspace's own entry, and a member is reached by its `path`",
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
