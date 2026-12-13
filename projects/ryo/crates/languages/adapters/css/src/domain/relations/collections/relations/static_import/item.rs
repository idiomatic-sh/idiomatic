//! The `static_import` relation of the language: every `@import`, by the path of the run it imports (the adapter resolves the url the
//! library decoded against the stylesheet's own path). An `@import` brings in every rule of the stylesheet it names and binds no name
//! it could list: its binding is the unknown value of that.

use crate::domain::file_view::types::CssFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_targets::interface::WalkedTargets as _;
use ryo_language::StaticImport;

/// The item the engine's fill of the relation is registered on.
pub(crate) struct StaticImportItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    StaticImportItem<I> => StaticImport, file('f, CssFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        readers.targets().static_import_rows(file.syntax, words, rows);
    }
}
