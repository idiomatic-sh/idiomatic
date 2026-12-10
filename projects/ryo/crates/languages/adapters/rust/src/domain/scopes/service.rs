//! The `scopes` service: free functions named by verb that say what encloses an element, with no
//! IO and no ports. The file's module, a nested module, an `impl`, a trait and a function are scopes; what no scope encloses belongs to
//! the file's module.

use super::types::Namelessness;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{ancestors, child, kind};
use crate::domain::syntax::types::Kind;
use ryo_language::Tree;

use super::constants::FILE_OWNER;

/// The nearest function that encloses the element at `at`, itself not counted.
#[must_use = "discarding the returned value drops computed data"]
fn enclosing_function(
    tree: &Tree<'_>,
    at: ryo_language::Position,
) -> Option<ryo_language::Position> {
    ancestors(tree, at).find(|each| kind(tree, *each) == Kind::Node(Node::Fn))
}

/// The scope that directly encloses the scope at `at`: the nearest function, `impl`, trait or module that holds it, or the module of the
/// file, which is the root and encloses itself.
#[must_use = "discarding the returned value drops computed data"]
fn enclosing_scope(tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::Position {
    ancestors(tree, at)
        .find(|each| {
            matches!(
                kind(tree, *each),
                Kind::Node(Node::Fn | Node::Impl | Node::Trait | Node::Module)
            )
        })
        .unwrap_or(FILE_OWNER)
}

/// The owner of the element at `at`: the function that encloses it, or the file.
#[must_use = "discarding the returned value drops computed data"]
fn owner(tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
    ryo_language::Cells::node_id(
        &ryo_language::CellsService,
        tree.file,
        enclosing_function(tree, at).unwrap_or(FILE_OWNER),
    )
}

/// Whether the element at `at` is a `fn` that writes no name: what the parser makes of a broken one, which declares nothing.
#[must_use = "discarding the returned value drops computed data"]
fn is_nameless_function(tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness {
    if kind(tree, at) == Kind::Node(Node::Fn) && child(tree, at, Kind::Node(Node::Name)).is_none() {
        Namelessness::Nameless
    } else {
        Namelessness::Named
    }
}

/// Stateless service implementing `Scopes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScopesService;

impl super::interface::Scopes for ScopesService {
    #[cfg(test)]
    fn enclosing_function(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Position> {
        enclosing_function(tree, at)
    }

    fn enclosing_scope(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> ryo_language::Position {
        enclosing_scope(tree, at)
    }

    fn owner(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
        owner(tree, at)
    }

    fn is_nameless_function(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness {
        is_nameless_function(tree, at)
    }
}
