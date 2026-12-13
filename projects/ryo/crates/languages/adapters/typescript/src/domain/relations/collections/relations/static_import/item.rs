//! TypeScript `static_import` rows from its standard syntax tree: every import declaration, every dynamic `import(..)` and every call of
//! `require`, whose binding is unknown and whose module is unknown unless a string names it.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::imports::interface::Imports as _;
use crate::domain::relations::interface::ReadImports;

/// Reads the `static-import` rows of one TypeScript file from its syntax tree.
pub(crate) struct StaticImportItem<I>(core::marker::PhantomData<I>);

// The engine fills `static-import` from the walked file: every row of the file, once.
ryo_language::fills! {
    StaticImportItem<I> => ryo_language::StaticImport, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadImports) |file, words, rows| {
        readers.imports().static_import_rows(file, words, rows);
    }
}
