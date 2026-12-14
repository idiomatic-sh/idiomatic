//! The `defines` relation of the language: every name bound in a Python scope.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `defines` rows of one Python file from its syntax tree.
pub(crate) struct DefinesItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> DefinesItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    DefinesItem<I> => ryo_language::Defines, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.lexical.defines_rows(file, words, rows);
    }
}
