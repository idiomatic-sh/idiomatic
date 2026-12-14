//! TypeScript `static_import` rows from its standard syntax tree: every import declaration, every dynamic `import(..)` and every call of
//! `require`, whose binding is unknown and whose module is unknown unless a string names it.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::imports::interface::Imports as _;
use crate::domain::imports::service::ImportsService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `static-import` rows of one TypeScript file from its syntax tree.
pub(super) struct StaticImportItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> StaticImportItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `static-import` from the walked file: every row of the file, once.
impl<I> FillItem for StaticImportItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::StaticImport;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method StaticImportItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            ImportsService::new(kit).static_import_rows(file, words, rows);
        }
    }
}
