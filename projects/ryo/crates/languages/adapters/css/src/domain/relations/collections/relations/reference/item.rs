//! The `reference` relation of the language: every `url(..)` outside an `@import` and an `@namespace`, by the path of the run it
//! points at (the adapter resolves the url the library decoded against the stylesheet's own path), owned by the declaration or rule it
//! is written in.

use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::Reference;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ReferenceItem<I, R> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Reader selected when the worker was built.
    targets: R,
}

impl<I, R> ReferenceItem<I, R> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, targets: R) -> Self {
        Self {
            instruments,
            targets,
        }
    }
}

impl<I, R> FillItem for ReferenceItem<I, R>
where
    I: Instruments,
    R: WalkedTargetsServicePort<I>,
{
    type Instruments = I;
    type Relation = Reference;
    type File<'a> = CssFile<'a>;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            for row in self.targets.reference_rows(file.syntax, words) {
                rows.write(row);
            }
        }
    }
}
