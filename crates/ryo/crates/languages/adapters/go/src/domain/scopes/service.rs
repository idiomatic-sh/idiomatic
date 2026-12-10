//! Implementation of `Scopes`.

use super::interface::Scopes;
use super::types::Scopeness;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{is_root, kind, parent};
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::{Cells as _, CellsService, NodeId, Position};

/// Stateless service implementing `Scopes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScopesService;

impl Scopes for ScopesService {
    fn scopeness(&self, kind: Kind) -> Scopeness {
        if matches!(kind, Kind::Node(Node::FuncDecl | Node::FuncLit)) {
            Scopeness::Scope
        } else {
            Scopeness::Inner
        }
    }

    fn enclosing(&self, tree: &WalkedTree<'_>, at: Position) -> Position {
        let mut above = parent(tree, at);
        while is_root(tree, above) == Rootness::Inner
            && self.scopeness(kind(tree, above)) == Scopeness::Inner
        {
            above = parent(tree, above);
        }
        above
    }

    fn owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        CellsService.node_id(tree.file, self.enclosing(tree, at))
    }

    fn scope_owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        if is_root(tree, at) == Rootness::Root {
            CellsService.node_id(tree.file, at)
        } else {
            self.owner(tree, at)
        }
    }
}
