//! TypeScript `pattern_child` rows: the edges of the regular-expression patterns the file carries, in pattern order.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternChildRowsServicePort as _;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::PatternChild;

/// Reads the `pattern-child` rows of one TypeScript file from its lazily parsed regex patterns.
pub(super) struct PatternChildItem<I, T> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound patterns operations.
    patterns: T,
}

impl<I, T> PatternChildItem<I, T> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, patterns: T) -> Self {
        Self {
            instruments,
            patterns,
        }
    }
}

// The engine fills `pattern-child` from the walked file: every element of a pattern under another of its own.
ryo_language::fills! {
    PatternChildItem<I, T: PatternsServicePort<Instruments = I>> => PatternChild,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        T::PatternChildRows::from((&owner.patterns,rows)).pattern_child_rows(file,words);
    }
}
