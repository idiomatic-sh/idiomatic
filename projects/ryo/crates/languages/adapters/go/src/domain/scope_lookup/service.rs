//! Implementation of `ScopeLookupServicePort`.

use super::interface::ScopeLookupServicePort;
use super::types::Scopeness;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{is_root, kind, parent};
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::{Cells as _, CellsService, NodeId, Position};

/// Read scopes from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct ScopeLookupService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: ryo_language::Instruments> ScopeLookupService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: ryo_language::Instruments> ScopeLookupServicePort for ScopeLookupService<I> {
    fn scopeness(&self, kind: Kind) -> Scopeness {
        if matches!(kind, Kind::Node(Node::FuncDecl | Node::FuncLit)) {
            Scopeness::Scope
        } else {
            Scopeness::Inner
        }
    }

    fn enclosing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        let mut above = parent(tree, at);
        while is_root(tree, above) == Rootness::Inner
            && self.scopeness(kind(tree, above)) == Scopeness::Inner
        {
            above = parent(tree, above);
        }
        above
    }

    fn owner(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>, at: Position) -> NodeId {
        CellsService.node_id(tree.file, self.enclosing(tree, at))
    }

    fn scope_owner(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                "::ScopeLookupService.scope_owner"
            )),
            || {
                if is_root(tree, at) == Rootness::Root {
                    CellsService.node_id(tree.file, at)
                } else {
                    self.owner(tree, at)
                }
            },
        )
    }
}
