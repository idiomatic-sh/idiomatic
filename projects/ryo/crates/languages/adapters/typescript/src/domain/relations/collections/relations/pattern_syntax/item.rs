//! TypeScript `pattern_syntax` rows: every element of the regular-expression patterns the file carries.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, T> FillItem for PatternSyntaxItem<I, T>
where
    I: Instruments,
    T: PatternsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::PatternSyntax;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method PatternSyntaxItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.patterns.pattern_syntax_rows(file,words,rows);
        }
    }
}
