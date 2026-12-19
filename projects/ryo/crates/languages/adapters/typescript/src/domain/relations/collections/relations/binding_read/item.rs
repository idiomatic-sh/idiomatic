//! TypeScript `binding_read` rows: each identifier reference, with how it uses its name and what the parser's semantic pass binds it
//! to: one declaration, a name declared more than once, a name the language provides, or nothing.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::bindings::types::BindingWordCache;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::BindingRead;
use ryo_language::Integer;
use ryo_language::RelationsItem;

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
ryo_language::fills! {
    BindingReadItem<I, V: FileViewServicePort<Instruments = I>, S: SyntaxReadingServicePort<Instruments = I>, N: NameFactsServicePort<Instruments = I>, L: ScopesServicePort<Instruments = I>, B: BindingsServicePort<Instruments = I>> => BindingRead,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <BindingRead as RelationsItem>::Row;
        let file = &*file;
        let Some(semantics) = file.semantics else {
            return;
        };
        if semantics.references.is_empty() {
            return;
        }
        let bindings = &owner.bindings;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = owner.syntax.word_sink(words, &mut word_buf);
        {
            let mut index = file.model.bindings.borrow_mut();
            bindings.indexed(file, &mut index);
        }
        let index = file.model.bindings.borrow();
        let mut cache = BindingWordCache::default();
        for fact in &semantics.references {
            let at = fact.at;
            let name = owner.names.identifier(file, &mut words, at);
            let scope = owner.scopes.enclosing(file, at);
            let phase = bindings.phase_from_scope(file, scope);
            let context = bindings.cached_context(&mut words, &mut cache, fact.flags);
            let state_kind = bindings.classify_reference(&words, &index, fact, name);
            let state = bindings.cached_state(&mut words, &mut cache, state_kind);
            rows.write(Row {
                reference: owner.views.node_cell(file, at),
                name,
                scope: owner.views.node_cell(file, scope),
                phase: owner.views.node_cell(file, phase),
                context,
                state,
                since_major: Integer::from(0),
                since_minor: Integer::from(0),
                file: file.file,
                span: owner.views.span_at(file, at),
            });
        }
    }
}
