//! The `reference` relation of the language: every name reference in a Python file.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `reference` rows of one Python file from its syntax tree.
pub(crate) struct ReferenceItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ReferenceItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    ReferenceItem<I> => ryo_language::Reference, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.lexical.reference_rows(file, words, rows);
    }
    key(ryo_language::Column::Reference(ryo_language::ReferenceColumn::Occurrence)) |file, words, key, rows| {
        file.keyed.reference_rows_of(file, words, key, rows);
    }
}
