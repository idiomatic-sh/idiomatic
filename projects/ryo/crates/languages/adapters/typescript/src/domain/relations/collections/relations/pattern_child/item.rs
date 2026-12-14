//! TypeScript `pattern_child` rows: the edges of the regular-expression patterns the file carries, in pattern order.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, T> FillItem for PatternChildItem<I, T>
where
    I: Instruments,
    T: PatternsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::PatternChild;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method PatternChildItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.patterns.pattern_child_rows(file,words,rows);
        }
    }
}
