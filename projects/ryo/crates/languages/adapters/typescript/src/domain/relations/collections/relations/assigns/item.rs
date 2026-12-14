//! TypeScript assigns rows.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, V, N, L> FillItem for AssignsItem<I, V, N, L>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Assigns;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method AssignsItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Assigns as RelationsItem>::Row;
            let file = &*file;
            for at in self.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::VariableDeclarator),
                    Kind::Node(Node::AssignmentExpression),
                ],
            ) {
                let Some(assigned) = self.names.assignment(file, at) else {
                    continue;
                };
                rows.write(Row {
                    occurrence: self.views.node_cell(file, at),
                    binding: self.views.node_cell(file, assigned.binding),
                    value: self.views.node_cell(file, assigned.value),
                    owner: self.scopes.owner(file, at),
                    file: file.file,
                    span: self.views.span_at(file, assigned.value),
                });
            }
        }
    }
}
