//! TypeScript `static_import` rows from its standard syntax tree: every import declaration, every dynamic `import(..)` and every call of
//! `require`, whose binding is unknown and whose module is unknown unless a string names it.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::imports::interface::ImportsServicePort;
use crate::domain::imports::interface::StaticImportRowsServicePort as _;
use ryo_language::StaticImport;

/// Reads the `static-import` rows of one TypeScript file from its syntax tree.
pub(super) struct StaticImportItem<I, M> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound imports operations.
    imports: M,
}

impl<I, M> StaticImportItem<I, M> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, imports: M) -> Self {
        Self {
            instruments,
            imports,
        }
    }
}

// The engine fills `static-import` from the walked file: every row of the file, once.
ryo_language::fills! {
    StaticImportItem<I, M: ImportsServicePort<Instruments = I>> => StaticImport,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        M::StaticImportRows::from((&owner.imports,rows)).static_import_rows(file, words);
    }
}
