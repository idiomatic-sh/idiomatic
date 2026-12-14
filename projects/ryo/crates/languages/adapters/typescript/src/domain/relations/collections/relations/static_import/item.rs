//! TypeScript `static_import` rows from its standard syntax tree: every import declaration, every dynamic `import(..)` and every call of
//! `require`, whose binding is unknown and whose module is unknown unless a string names it.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::imports::interface::Imports as _;
use crate::domain::imports::service::ImportsService;

/// Reads the `static-import` rows of one TypeScript file from its syntax tree.
pub(crate) struct StaticImportItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> StaticImportItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `static-import` from the walked file: every row of the file, once.
ryo_language::fills! {
    StaticImportItem<I> => ryo_language::StaticImport, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        ImportsService::new(kit).static_import_rows(file, words, rows);
    }
}
