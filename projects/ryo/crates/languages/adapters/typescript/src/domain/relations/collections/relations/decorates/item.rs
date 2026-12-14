//! TypeScript decorates rows.

use crate::domain::decorations::interface::Decorations as _;
use crate::domain::decorations::service::DecorationsService;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `decorates` rows of one TypeScript file from its syntax tree.
pub(super) struct DecoratesItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> DecoratesItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `decorates` from the walked file: every row of the file, once.
impl<I> FillItem for DecoratesItem<I>
where
    I: Instruments,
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
            DecorationsService::new(kit).decorates_rows(file, words, rows);
        }
    }
}
