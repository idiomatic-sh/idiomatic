//! TypeScript `pattern_child` rows: the edges of the regular-expression patterns the file carries, in pattern order.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `pattern-child` rows of one TypeScript file from its lazily parsed regex patterns.
pub(super) struct PatternChildItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> PatternChildItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `pattern-child` from the walked file: every element of a pattern under another of its own.
impl<I> FillItem for PatternChildItem<I>
where
    I: Instruments,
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
            PatternsService::new(kit).pattern_child_rows(file,words,rows);
        }
    }
}
