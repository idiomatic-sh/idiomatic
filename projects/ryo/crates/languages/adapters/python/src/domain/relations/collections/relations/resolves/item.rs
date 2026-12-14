//! The `resolves` relation of the language: lexical resolution of references to definitions.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `resolves` rows of one Python file from its syntax tree.
pub(crate) struct ResolvesItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ResolvesItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    ResolvesItem<I> => ryo_language::Resolves, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.lexical.resolves_rows(file, words, rows);
    }
    key(ryo_language::Column::Resolves(ryo_language::ResolvesColumn::Occurrence)) |file, words, key, rows| {
        file.keyed.resolves_rows_of(file, words, key, rows);
    }
}
