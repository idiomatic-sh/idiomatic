//! The `binding_use` relation of the language: pairs of binding events reaching reads in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::types::IndexedFile;

/// Reads the `binding_use` rows of one Python file from its syntax tree.
pub(crate) struct BindingUseItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingUseItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    BindingUseItem<I> => ryo_language::BindingUse, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.bindings.binding_use_rows(file, words, rows);
    }
}
