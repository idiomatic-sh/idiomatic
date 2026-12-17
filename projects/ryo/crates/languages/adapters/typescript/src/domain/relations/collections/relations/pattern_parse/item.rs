//! TypeScript `pattern_parse` rows: the outcome of each regular-expression pattern the file carries, as the language's library read it.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternParseRowsServicePort as _;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::PatternParse;

/// Reads the `pattern-parse` rows of one TypeScript file from its syntax tree.
pub(super) struct PatternParseItem<I, T> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound patterns operations.
    patterns: T,
}

impl<I, T> PatternParseItem<I, T> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, patterns: T) -> Self {
        Self {
            instruments,
            patterns,
        }
    }
}

// The engine fills `pattern-parse` from the walked file: what the library made of each pattern a carrier gives it.
ryo_language::fills! {
    PatternParseItem<I, T: PatternsServicePort<Instruments = I>> => PatternParse,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        T::PatternParseRows::from((&owner.patterns,rows)).pattern_parse_rows(file,words);
    }
}
