//! TypeScript `static_call` rows.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `static-call` rows of one TypeScript file from its syntax tree.
pub(super) struct StaticCallItem<I, V, S, N, L> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, V, S, N, L> StaticCallItem<I, V, S, N, L> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, scopes: L) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
            scopes,
        }
    }
}

// The engine fills `static-call` from the walked file: every row of the file, once.
impl<I, V, S, N, L> FillItem for StaticCallItem<I, V, S, N, L>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::StaticCall;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method StaticCallItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::StaticCall as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::CallExpression),
                    Kind::Node(Node::NewExpression),
                ],
            ) {
                let Some(callee) = self.names.nodes(file, at).next() else {
                    continue;
                };
                rows.write(Row {
                    occurrence: self.views.node_cell(file, at),
                    owner: self.scopes.owner(file, at),
                    target: self.names.target(file, &mut words, callee),
                    file: file.file,
                    span: self.views.span_at(file, callee),
                });
            }
        }
    }
}
