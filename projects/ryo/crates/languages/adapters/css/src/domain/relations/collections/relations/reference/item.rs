//! The `reference` relation of the language: every `url(..)` outside an `@import` and an `@namespace`, by the path of the run it
//! points at (the adapter resolves the url the library decoded against the stylesheet's own path), owned by the declaration or rule it
//! is written in.

use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::Reference;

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

ryo_language::fills! {
    ReferenceItem<I, R: WalkedTargetsServicePort<I>> => Reference,
    file<'f>(CssFile<'f>) |file, words, rows, _kit, owner| {
        for row in owner.targets.reference_rows(file.syntax, words) {
            rows.write(row);
        }
    }
}
