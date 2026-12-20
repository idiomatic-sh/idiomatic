//! TypeScript `binding_use` rows: each identifier reference the parser's semantic pass resolves, once for each declaration of the name
//! it resolves to that the file's `defines` rows hold.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::BindingUse;
use ryo_language::RelationsItem;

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
ryo_language::fills! {
    BindingUseItem<I, V: FileViewServicePort<Instruments = I>, S: SyntaxReadingServicePort<Instruments = I>, L: ScopesServicePort<Instruments = I>, B: BindingsServicePort<Instruments = I>> => BindingUse,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <BindingUse as RelationsItem>::Row;
        let file = &*file;
        let bindings = &owner.bindings;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = owner.syntax.word_sink(words, &mut word_buf);
        for at in owner.views.of_kinds(
            file,
            &[Kind::Node(Node::Identifier), Kind::Node(Node::JSXIdentifier)],
        ) {
            let crate::domain::bindings::types::ReferenceContext::Present(context) =
                bindings.context(file, &mut words, at)
            else {
                continue;
            };
            {
                let mut index = file.model.bindings.borrow_mut();
                bindings.indexed(file, &mut index);
            }
            let index = file.model.bindings.borrow();
            let candidates = bindings.candidates(file, &index, at);
            let certainty = bindings.certainty(&mut words, candidates);
            for candidate in candidates {
                rows.write(Row {
                    reference: owner.views.node_cell(file, at),
                    binding: owner.views.node_cell(file, candidate.at),
                    scope: owner.views.node_cell(file, owner.scopes.enclosing(file, at)),
                    phase: owner.views.node_cell(file, bindings.phase(file, at)),
                    context,
                    certainty,
                    file: file.file,
                    span: owner.views.span_at(file, at),
                });
            }
        }
    }
}
