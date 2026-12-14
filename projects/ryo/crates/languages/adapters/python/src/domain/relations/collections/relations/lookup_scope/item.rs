//! The `lookup_scope` relation of the language: lookup scope of each reference in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::types::IndexedFile;

/// Reads the `lookup_scope` rows of one Python file from its syntax tree.
pub(crate) struct LookupScopeItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> LookupScopeItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    LookupScopeItem<I> => ryo_language::LookupScope, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.bindings.lookup_scope_rows(file, words, rows);
    }
    key(ryo_language::Column::LookupScope(ryo_language::LookupScopeColumn::Reference)) |file, words, key, rows| {
        file.keyed.lookup_scope_rows_of(file, words, key, rows);
    }
}
