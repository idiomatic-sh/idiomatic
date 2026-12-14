//! TypeScript `pattern_parse` rows: the outcome of each regular-expression pattern the file carries, as the language's library read it.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;

/// Reads the `pattern-parse` rows of one TypeScript file from its syntax tree.
pub(crate) struct PatternParseItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> PatternParseItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `pattern-parse` from the walked file: what the library made of each pattern a carrier gives it.
ryo_language::fills! {
    PatternParseItem<I> => ryo_language::PatternParse, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        PatternsService::new(kit).pattern_parse_rows(file,words,rows);
    }
}
