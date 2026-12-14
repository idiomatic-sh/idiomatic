//! The `reference` relation of the language: every `url(..)` outside an `@import` and an `@namespace`, by the path of the run it
//! points at (the adapter resolves the url the library decoded against the stylesheet's own path), owned by the declaration or rule it
//! is written in.

use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::{WalkedTargets as _, WriteTargets as _};
use crate::domain::walked_targets::service::WalkedTargetsService;
use ryo_language::Reference;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ReferenceItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> ReferenceItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for ReferenceItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Reference;
    type File<'a> = CssFile<'a, I>;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            WalkedTargetsService.writer(kit).reference_rows(file.syntax, words, rows);
        }
    }
}
