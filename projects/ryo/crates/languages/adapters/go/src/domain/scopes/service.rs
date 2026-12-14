//! Implementation of `ScopesServicePort`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::TreeRead as _;

/// Project rows using the worker's chosen reader.
pub(super) struct ScopesService<I, R> {
    /// Recorder for delivery through the last row.
    instruments: I,
    /// Syntax lookup.
    reader: R,
}
impl<I: ryo_language::Instruments, R: ScopeLookupServicePort> ScopesService<I, R> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}
impl<I: ryo_language::Instruments, R: ScopeLookupServicePort> super::interface::ScopesServicePort
    for ScopesService<I, R>
{
    fn scope_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::ScopeRow> + 'a {
        let measurement = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ScopeWriter.scope_rows)
        )));
        [
            Kind::Node(Node::File),
            Kind::Extra(Extra::ModFile),
            Kind::Node(Node::FuncDecl),
            Kind::Node(Node::FuncLit),
        ]
        .into_iter()
        .flat_map(move |wanted| tree.table.ids_of_kind(kind_bits(wanted)))
        .map(move |&at| {
            let _span = &measurement;
            ryo_language::ScopeRow {
                parent: self.reader.scope_owner(tree, at),
                child: node_cell(tree, at),
                file: tree.file,
                span: span_of(tree, at),
            }
        })
    }
}
