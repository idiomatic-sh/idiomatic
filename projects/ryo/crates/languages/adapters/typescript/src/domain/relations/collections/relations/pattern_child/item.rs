//! TypeScript `pattern_child` rows: the edges of the regular-expression patterns the file carries, in pattern order.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;

/// Reads the `pattern-child` rows of one TypeScript file from its lazily parsed regex patterns.
pub(crate) struct PatternChildItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> PatternChildItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `pattern-child` from the walked file: every element of a pattern under another of its own.
ryo_language::fills! {
    PatternChildItem<I> => ryo_language::PatternChild, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        PatternsService::new(kit).pattern_child_rows(file,words,rows);
    }
}
