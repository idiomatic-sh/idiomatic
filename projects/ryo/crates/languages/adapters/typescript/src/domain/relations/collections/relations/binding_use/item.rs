//! TypeScript `binding_use` rows: each identifier reference the parser's semantic pass resolves, once for each declaration of the name
//! it resolves to that the file's `defines` rows hold.

use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `binding_use` rows of one TypeScript file from its syntax tree.
pub(super) struct BindingUseItem<I, V, S, L, B> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound scopes operations.
    scopes: L,
    /// Worker-bound bindings operations.
    bindings: B,
}

impl<I, V, S, L, B> BindingUseItem<I, V, S, L, B> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, syntax: S, scopes: L, bindings: B) -> Self {
        Self {
            instruments,
            views,
            syntax,
            scopes,
            bindings,
        }
    }
}

// The engine fills `binding-use` from the walked file: every row of the file, once.
impl<I, V, S, L, B> FillItem for BindingUseItem<I, V, S, L, B>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
    B: BindingsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::BindingUse;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method BindingUseItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::BindingUse as RelationsItem>::Row;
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
                let candidates = bindings.candidates(file, &index, at);
                let certainty = bindings.certainty(&mut words, candidates);
                for candidate in candidates {
                    rows.write(Row {
                        reference: self.views.node_cell(file, at),
                        binding: self.views.node_cell(file, candidate.at),
                        scope: self.views.node_cell(file, self.scopes.enclosing(file, at)),
                        phase: self.views.node_cell(file, bindings.phase(file, at)),
                        context,
                        certainty,
                        file: file.file,
                        span: self.views.span_at(file, at),
                    });
                }
            }
        }
    }
}
