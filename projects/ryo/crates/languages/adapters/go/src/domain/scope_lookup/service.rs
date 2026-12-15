//! Implementation of `ScopeLookupServicePort`.
use super::interface::ScopeLookupServicePort;
use super::types::Scopeness;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service as syntax;
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::{Instruments, NodeId, PointName, Position};

/// Read scopes from a Go syntax tree.
#[derive(Clone, Debug)]
pub(super) struct ScopeLookupService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: Instruments> ScopeLookupService<I> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> ScopeLookupServicePort for ScopeLookupService<I> {
    fn scopeness(&self, kind: Kind) -> Scopeness {
        if matches!(kind, Kind::Node(Node::FuncDecl | Node::FuncLit)) {
            Scopeness::Scope
        } else {
            Scopeness::Inner
        }
    }

    fn enclosing(&self, tree: &WalkedTree<'_>, at: Position) -> Position {
        let mut above = syntax::parent(tree, at);
        while syntax::is_root(tree, above) == Rootness::Inner
            && self.scopeness(syntax::kind(tree, above)) == Scopeness::Inner
        {
            above = syntax::parent(tree, above);
        }
        above
    }

    fn owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        syntax::node_cell(tree, self.enclosing(tree, at))
    }

    fn scope_owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeLookupService.scope_owner)
            )),
            || {
                if syntax::is_root(tree, at) == Rootness::Root {
                    syntax::node_cell(tree, at)
                } else {
                    self.owner(tree, at)
                }
            },
        )
    }
}
