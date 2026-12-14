//! The `qualified_name` relation of the language: statically resolved dotted names.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `qualified_name` rows of one Python file from its syntax tree.
pub(crate) struct QualifiedNameItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> QualifiedNameItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    QualifiedNameItem<I> => ryo_language::QualifiedName, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.lexical.qualified_name_rows(file, words, rows);
    }
}
