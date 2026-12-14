//! TypeScript `string_literal` rows from its standard syntax tree: string literals, and template literals with no substitution,
//! each with the value the parser decoded (a template's cooked value).

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `string-literal` rows of one TypeScript file from its syntax tree.
pub(super) struct StringLiteralItem<I, V, S, N, L> {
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

impl<I, V, S, N, L> StringLiteralItem<I, V, S, N, L> {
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

// The engine fills `string-literal` from the walked file: every row of the file, once.
impl<I, V, S, N, L> FillItem for StringLiteralItem<I, V, S, N, L>
where
    I: Instruments,
    V: FileViewServicePort,
    S: SyntaxReadingServicePort,
    N: NameFactsServicePort,
    L: ScopesServicePort,
{
    type Instruments = I;
    type Relation = ryo_language::StringLiteral;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::StringLiteral as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            // FillItem has no worker receiver. Keep its static reader explicit until that contract changes.
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::Literal),
                    Kind::Node(Node::TemplateLiteral),
                ],
            ) {
                let Some(value) = self.names.string(file, &mut words, at) else {
                    continue;
                };
                rows.write(Row {
                    occurrence: self.views.node_cell(file, at),
                    owner: self.scopes.owner(file, at),
                    value,
                    file: file.file,
                    span: self.views.span_at(file, at),
                    import: self.syntax.specifier(file, at),
                });
            }
        }
    }
}
