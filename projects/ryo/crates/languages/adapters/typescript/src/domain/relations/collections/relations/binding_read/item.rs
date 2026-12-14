//! TypeScript `binding_read` rows: each identifier reference, with how it uses its name and what the parser's semantic pass binds it
//! to: one declaration, a name declared more than once, a name the language provides, or nothing.

use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Integer;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `binding_read` rows of one TypeScript file from its syntax tree.
pub(super) struct BindingReadItem<I, V, S, N, L, B> {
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
    /// Worker-bound bindings operations.
    bindings: B,
}

impl<I, V, S, N, L, B> BindingReadItem<I, V, S, N, L, B> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        instruments: I,
        views: V,
        syntax: S,
        names: N,
        scopes: L,
        bindings: B,
    ) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
            scopes,
            bindings,
        }
    }
}

// The engine fills `binding-read` from the walked file: every row of the file, once.
impl<I, V, S, N, L, B> FillItem for BindingReadItem<I, V, S, N, L, B>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
    B: BindingsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::BindingRead;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method BindingReadItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::BindingRead as RelationsItem>::Row;
            let file = &*file;
            let bindings = &self.bindings;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(
                file,
                &[Kind::Node(Node::Identifier), Kind::Node(Node::JSXIdentifier)],
            ) {
                let Some(context) = bindings.context(file, &mut words, at) else {
                    continue;
                };
                let index = bindings.indexed(file, &file.model.bindings);
                let state = bindings.state(file, &mut words, &index, at);
                rows.write(Row {
                    reference: self.views.node_cell(file, at),
                    name: self.names.identifier(file, &mut words, at),
                    scope: self.views.node_cell(file, self.scopes.enclosing(file, at)),
                    phase: self.views.node_cell(file, bindings.phase(file, at)),
                    context,
                    state,
                    since_major: Integer::from(0),
                    since_minor: Integer::from(0),
                    file: file.file,
                    span: self.views.span_at(file, at),
                });
            }
        }
    }
}
