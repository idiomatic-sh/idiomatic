//! TypeScript `binding_use` rows: each identifier reference the parser's semantic pass resolves, once for each declaration of the name
//! it resolves to that the file's `defines` rows hold.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::bindings::types::{BindingCertainty, BindingWordCache};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::ScopesServicePort;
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
            let Some(first) = fact.declaration else {
                continue;
            };
            let candidates = bindings.candidates_at(&index, first);
            if candidates.is_empty() {
                continue;
            }
            let at = fact.at;
            let context = bindings.cached_context(&mut words, &mut cache, fact.flags);
            let certainty_kind = if candidates.len() > 1 {
                BindingCertainty::Alternative
            } else {
                BindingCertainty::Unique
            };
            let certainty = bindings.cached_certainty(&mut words, &mut cache, certainty_kind);
            let reference = owner.views.node_cell(file, at);
            let scope_pos = owner.scopes.enclosing(file, at);
            let scope = owner.views.node_cell(file, scope_pos);
            let phase = owner.views.node_cell(file, bindings.phase_from_scope(file, scope_pos));
            let span = owner.views.span_at(file, at);
            for candidate in candidates {
                rows.write(Row {
                    reference,
                    binding: owner.views.node_cell(file, candidate.at),
                    scope,
                    phase,
                    context,
                    certainty,
                    file: file.file,
                    span,
                });
            }
        }
    }
}
