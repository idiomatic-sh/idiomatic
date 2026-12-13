//! Implementation of `Scopes`.

use super::interface::Scopes;
use super::types::ScopeWriter;
use super::types::Scopeness;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{is_root, kind, parent};
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::TreeRead as _;
use ryo_language::{Cells as _, CellsService, NodeId, Position};

/// Stateless service implementing `Scopes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScopesService;

impl Scopes for ScopesService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = ScopeWriter<'i, I>;
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        ScopeWriter { instruments }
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
        if is_root(tree, at) == Rootness::Root {
            CellsService.node_id(tree.file, at)
        } else {
            self.owner(tree, at)
        }
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteScopes for ScopeWriter<'_, I> {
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
                    parent: ScopesService.scope_owner(tree, at),
                    child: node_cell(tree, at),
                    file: tree.file,
                    span: span_of(tree, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
