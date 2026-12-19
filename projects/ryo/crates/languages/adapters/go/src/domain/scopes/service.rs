//! Implementation of `ScopesServicePort`.

use super::interface::ScopesServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::ScopeRow;
/// Project rows using the worker's chosen reader.
pub(super) struct ScopesService<I, R> {
    /// Recorder for delivery through the last row.
    instruments: I,
    /// Syntax lookup.
    reader: R,
}
impl<I: Instruments, R: ScopeLookupServicePort> ScopesService<I, R> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}
impl<I: Instruments, R: ScopeLookupServicePort> ScopesServicePort for ScopesService<I, R> {
    fn scope_rows<'a>(&'a self, tree: &'a WalkedTree<'_>) -> impl Iterator<Item = ScopeRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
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
        .flat_map(move |wanted| &tree.table[syntax_types::kind_bits(wanted)])
        .map(move |&at| {
            let _span = &measurement;
            ScopeRow {
                parent: self.reader.scope_owner(tree, at),
                child: self.reader.node(tree, at),
                file: tree.file,
                span: Element::from((tree.table, at)).span,
            }
        })
    }
}
