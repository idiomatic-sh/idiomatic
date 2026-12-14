//! TypeScript `pattern_parse` rows: the outcome of each regular-expression pattern the file carries, as the language's library read it.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, T> FillItem for PatternParseItem<I, T>
where
    I: Instruments,
    T: PatternsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::PatternParse;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method PatternParseItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.patterns.pattern_parse_rows(file,words,rows);
        }
    }
}
