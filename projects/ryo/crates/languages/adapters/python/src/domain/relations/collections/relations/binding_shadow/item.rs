//! The `binding_shadow` relation of the language: bindings shadowed by later bindings in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::types::IndexedFile;

/// Reads the `binding_shadow` rows of one Python file from its syntax tree.
pub(crate) struct BindingShadowItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingShadowItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    BindingShadowItem<I> => ryo_language::BindingShadow, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.bindings.binding_shadow_rows(file, words, rows);
    }
    key(ryo_language::Column::BindingShadow(ryo_language::BindingShadowColumn::Binding)) |file, words, key, rows| {
        file.keyed.binding_shadow_rows_of(file, words, key, rows);
    }
}
