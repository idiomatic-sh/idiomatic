//! TypeScript reference rows.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::name_facts::types::NameReference;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `reference` rows of one TypeScript file from its syntax tree.
pub(super) struct ReferenceItem<I, V, S, N, L> {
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

impl<I, V, S, N, L> ReferenceItem<I, V, S, N, L> {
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

// The engine fills `reference` from the walked file: every row of the file, once.
impl<I, V, S, N, L> FillItem for ReferenceItem<I, V, S, N, L>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Reference;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Reference as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::Identifier),
                    Kind::Node(Node::MemberExpression),
                    Kind::Node(Node::TSQualifiedName),
                ],
            ) {
                if self.names.referenced(file, at) != NameReference::Use {
                    continue;
                }
                rows.write(Row {
                    occurrence: self.views.node_cell(file, at),
                    owner: self.scopes.owner(file, at),
                    target: self.names.target(file, &mut words, at),
                    file: file.file,
                    span: self.views.span_at(file, at),
                });
            }
        }
    }
}
