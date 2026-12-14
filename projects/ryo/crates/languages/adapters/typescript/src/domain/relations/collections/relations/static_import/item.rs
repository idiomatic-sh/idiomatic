//! TypeScript `static_import` rows from its standard syntax tree: every import declaration, every dynamic `import(..)` and every call of
//! `require`, whose binding is unknown and whose module is unknown unless a string names it.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::imports::interface::ImportsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, M> FillItem for StaticImportItem<I, M>
where
    I: Instruments,
    M: ImportsServicePort<Instruments = I>,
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
            self.imports.static_import_rows(file, words, rows);
        }
    }
}
