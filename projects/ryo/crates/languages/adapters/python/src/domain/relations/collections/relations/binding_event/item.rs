//! The `binding_event` relation of the language: every lexical binding or deletion event in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::types::IndexedFile;

/// Reads the `binding_event` rows of one Python file from its syntax tree.
pub(crate) struct BindingEventItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingEventItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    BindingEventItem<I> => ryo_language::BindingEvent, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.bindings.binding_event_rows(file, words, rows);
    }
}
