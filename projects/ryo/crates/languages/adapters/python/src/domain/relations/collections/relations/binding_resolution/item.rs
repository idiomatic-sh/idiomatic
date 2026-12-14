//! The `binding_resolution` relation of the language: binding events resolving each read in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::types::IndexedFile;

/// Reads the `binding_resolution` rows of one Python file from its syntax tree.
pub(crate) struct BindingResolutionItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingResolutionItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    BindingResolutionItem<I> => ryo_language::BindingResolution, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.bindings.binding_resolution_rows(file, words, rows);
    }
}
