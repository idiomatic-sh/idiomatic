//! TypeScript assigns rows.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use ryo_language::Assigns;
use ryo_language::RelationsItem;

/// Reads the `assigns` rows of one TypeScript file from its syntax tree.
pub(super) struct AssignsItem<I, V, N, L> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound name facts operations.
    names: N,
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, V, N, L> AssignsItem<I, V, N, L> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, names: N, scopes: L) -> Self {
        Self {
            instruments,
            views,
            names,
            scopes,
        }
    }
}

// The engine fills `assigns` from the walked file: every row of the file, once.
ryo_language::fills! {
    AssignsItem<I, V: FileViewServicePort<Instruments = I>, N: NameFactsServicePort<Instruments = I>, L: ScopesServicePort<Instruments = I>> => Assigns,
    file<'f>(TypeScriptFile<'f>) |file, _words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <Assigns as RelationsItem>::Row;
        let file = &*file;
        for at in owner.views.of_kinds(
            file,
            &[
                Kind::Node(Node::VariableDeclarator),
                Kind::Node(Node::AssignmentExpression),
            ],
        ) {
            let crate::domain::name_facts::types::FoundAssignment::Present(assigned) =
                owner.names.assignment(file, at)
            else {
                continue;
            };
            rows.write(Row {
                occurrence: owner.views.node_cell(file, at),
                binding: owner.views.node_cell(file, assigned.binding),
                value: owner.views.node_cell(file, assigned.value),
                owner: owner.scopes.owner(file, at),
                file: file.file,
                span: owner.views.span_at(file, assigned.value),
            });
        }
    }
}
