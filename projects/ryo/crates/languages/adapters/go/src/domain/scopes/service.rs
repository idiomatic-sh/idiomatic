//! Implementation of `Scopes`.

use super::interface::Scopes;
use super::types::Scopeness;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::ReadSyntax as _;

use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::TreeRead as _;
use ryo_language::{NodeId, Position};

/// Provider-bound Scopes operations.
#[derive(Clone, Debug)]
pub(crate) struct ScopesService<I, C> {
    /// Node identifiers for relation rows.
    cells: C,
    /// Selected instruments for this provider.
    instruments: I,
}

impl<C: ryo_language::Cells, I: ryo_language::Instruments> ScopesService<I, C> {
    /// Bind the worker instruments and readers at provider construction.
    pub(crate) const fn new(cells: C, instruments: I) -> Self {
        Self { cells, instruments }
    }
}

impl<C: ryo_language::Cells, I: ryo_language::Instruments> Scopes for ScopesService<I, C> {
    fn node_id(&self, file: ryo_language::FileId, at: Position) -> NodeId {
        self.cells.node_id(file, at)
    }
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
        let mut above = tree.parent(at);
        while tree.is_root(above) == Rootness::Inner
            && self.scopeness(tree.kind(above)) == Scopeness::Inner
        {
            above = tree.parent(above);
        }
        above
    }

    fn owner(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>, at: Position) -> NodeId {
        self.cells.node_id(tree.file, self.enclosing(tree, at))
    }

    fn scope_owner(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        if tree.is_root(at) == Rootness::Root {
            self.cells.node_id(tree.file, at)
        } else {
            self.owner(tree, at)
        }
    }

    fn scope_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeWriter.scope_rows)
            )));
        for wanted in [
            Kind::Node(Node::File),
            Kind::Extra(Extra::ModFile),
            Kind::Node(Node::FuncDecl),
            Kind::Node(Node::FuncLit),
        ] {
            for &at in tree.table.ids_of_kind(kind_bits(wanted)) {
                rows.write(ryo_language::ScopeRow {
                    parent: self.scope_owner(tree, at),
                    child: self.cells.node_id(tree.file, at),
                    file: tree.file,
                    span: tree.span_of(at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
