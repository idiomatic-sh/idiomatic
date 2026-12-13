//! The `static_import` relation of the language: every import, by the path it imports. Its binding is the name it gives the package;
//! an import without one binds the name the package declares, which the file does not say, and `import . "p"` binds every exported
//! name of `p`: each has the unknown value of that.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::relations::interface::ReadViewsNames;
use ryo_language::StaticImport;

/// The reader the `parse` contract hands the `static_import` relation to, which reads its rows from a file's tree.
pub(crate) struct StaticImportItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    StaticImportItem<I> => StaticImport, file('f, GoFile<'f, I>) readers(readers: ReadViewsNames) |file, words, rows| {
        let words = readers.views().words(words, file.scratch);
        readers.names().static_import_rows(&file.tree, &words, rows);
    }
}
