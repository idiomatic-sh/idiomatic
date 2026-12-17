//! Implementation of `ScopeLookupServicePort`.

use super::interface::ScopeLookupServicePort;
use super::types::Scopeness;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::CellsServicePort;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
/// Read scopes from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct ScopeLookupService<I, C> {
    /// Worker recorder.
    instruments: I,
    /// Encoder selected for this worker.
    cells: C,
}
impl<I: Instruments, C: CellsServicePort> ScopeLookupService<I, C> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I, cells: C) -> Self {
        Self { instruments, cells }
    }
}
impl<I: Instruments, C: CellsServicePort> ScopeLookupServicePort for ScopeLookupService<I, C> {
    fn node(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.cells.node_id(tree.file, at)
    }
    fn scopeness(&self, kind: Kind) -> Scopeness {
        if matches!(kind, Kind::Node(Node::FuncDecl | Node::FuncLit)) {
            Scopeness::Scope
        } else {
            Scopeness::Inner
        }
    }

    fn enclosing(&self, tree: &WalkedTree<'_>, at: Position) -> Position {
        let mut above = Element::from((tree.table, at)).parent;
        while Rootness::from((tree.table, above)) == Rootness::Inner
            && self.scopeness(Kind::from((tree.table, above))) == Scopeness::Inner
        {
            above = Element::from((tree.table, above)).parent;
        }
        above
    }

    fn owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.cells.node_id(tree.file, self.enclosing(tree, at))
    }

    fn scope_owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeLookupService.scope_owner)
            )),
            || {
                if Rootness::from((tree.table, at)) == Rootness::Root {
                    self.cells.node_id(tree.file, at)
                } else {
                    self.owner(tree, at)
                }
            },
        )
    }
}
