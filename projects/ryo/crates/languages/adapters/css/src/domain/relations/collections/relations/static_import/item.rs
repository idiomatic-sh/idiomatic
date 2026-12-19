//! The `static_import` relation of the language: every `@import`, by the path of the run it imports (the adapter resolves the url the
//! library decoded against the stylesheet's own path). An `@import` brings in every rule of the stylesheet it names and binds no name
//! it could list: its binding is the unknown value of that.

use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::StaticImport;

/// The item the engine's fill of the relation is registered on.
pub(super) struct StaticImportItem<I, R> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Reader selected when the worker was built.
    targets: R,
}

impl<I, R> StaticImportItem<I, R> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, targets: R) -> Self {
        Self {
            instruments,
            targets,
        }
    }
}

ryo_language::fills! {
    StaticImportItem<I, R: WalkedTargetsServicePort<I>> => StaticImport,
    file<'f>(CssFile<'f>) |file, words, rows, _kit, owner| {
        for row in owner.targets.static_import_rows(file.syntax, words) {
            rows.write(row);
        }
    }
}
