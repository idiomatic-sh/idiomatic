//! TypeScript decorates rows.

use crate::domain::decorations::interface::DecorationsServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `decorates` rows of one TypeScript file from its syntax tree.
pub(super) struct DecoratesItem<I, D> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound decorations operations.
    decorations: D,
}

impl<I, D> DecoratesItem<I, D> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, decorations: D) -> Self {
        Self {
            instruments,
            decorations,
        }
    }
}

// The engine fills `decorates` from the walked file: every row of the file, once.
impl<I, D> FillItem for DecoratesItem<I, D>
where
    I: Instruments,
    D: DecorationsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Decorates;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method DecoratesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.decorations.decorates_rows(file, words, rows);
        }
    }
}
