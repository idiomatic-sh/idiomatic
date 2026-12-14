//! The `static_import` relation of the language: every `@import`, by the path of the run it imports (the adapter resolves the url the
//! library decoded against the stylesheet's own path). An `@import` brings in every rule of the stylesheet it names and binds no name
//! it could list: its binding is the unknown value of that.

use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::{WalkedTargets as _, WriteTargets as _};
use crate::domain::walked_targets::service::WalkedTargetsService;
use ryo_language::StaticImport;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct StaticImportItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> StaticImportItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for StaticImportItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = StaticImport;
    type File<'a> = CssFile<'a, I>;

    ryo_language::fills! {
        method StaticImportItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            WalkedTargetsService.writer(kit).static_import_rows(file.syntax, words, rows);
        }
    }
}
