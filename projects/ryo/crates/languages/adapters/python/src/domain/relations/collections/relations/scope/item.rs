//! The `scope` relation of the language: the module of a file, and a function, a class, a lambda or a comprehension, each under the
//! scope that encloses it, the module's for the outermost; the module encloses itself.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `scope` rows of one Python file from its syntax tree.
pub(crate) struct ScopeItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ScopeItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    ScopeItem<I> => ryo_language::Scope, file<'f>(IndexedFile<'f, I>) |file, _words, rows| {
        file.lexical.scope_rows(file, rows);
    }
    key(ryo_language::Column::Scope(ryo_language::ScopeColumn::Child)) |file, _words, key, rows| {
        file.keyed.scope_rows_of(file, key, rows);
    }
}
