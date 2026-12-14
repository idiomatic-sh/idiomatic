//! Emit the enumerated potential implicit-name catalog once per physical module.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Enumerated Python implicit-name providers; entries are potential origins, not live values.
pub(crate) struct ImplicitSymbolItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ImplicitSymbolItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    ImplicitSymbolItem<I> => ryo_language::ImplicitSymbol, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        file.lexical.implicit_symbol_rows(file, words, rows);
    }
}
