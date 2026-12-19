//! TypeScript `pattern_syntax` rows: every element of the regular-expression patterns the file carries.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternSyntaxRowsServicePort as _;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::PatternSyntax;

/// Reads the `pattern-syntax` rows of one TypeScript file from its lazily parsed regex patterns.
pub(super) struct PatternSyntaxItem<I, T> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound patterns operations.
    patterns: T,
}

impl<I, T> PatternSyntaxItem<I, T> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, patterns: T) -> Self {
        Self {
            instruments,
            patterns,
        }
    }
}

// The engine fills `pattern-syntax` from the walked file: every element of every pattern under a carrier.
ryo_language::fills! {
    PatternSyntaxItem<I, T: PatternsServicePort<Instruments = I>> => PatternSyntax,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        T::PatternSyntaxRows::from((&owner.patterns,rows)).pattern_syntax_rows(file,words);
    }
}
