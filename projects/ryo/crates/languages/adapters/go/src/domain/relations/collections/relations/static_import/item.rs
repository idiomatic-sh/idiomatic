//! The `static_import` relation of the language: every import, by the path it imports. Its binding is the name it gives the package;
//! an import without one binds the name the package declares, which the file does not say, and `import . "p"` binds every exported
//! name of `p`: each has the unknown value of that.

use crate::domain::file_view::interface::FileViewServicePort;

use crate::domain::go_names::interface::WriteNames;
use ryo_language::FillItem;
use ryo_language::StaticImport;

/// The reader the `parse` contract hands the `static_import` relation to, which reads its rows from a file's tree.
pub(super) struct StaticImportItem<I, V, R> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Bound domain reader.
    reader: R,
}
impl<I, V, R> StaticImportItem<I, V, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, views: V, reader: R) -> Self {
        Self {
            instruments,
            views,
            reader,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    R: WriteNames + Send + Sync + 'static,
> FillItem for StaticImportItem<I, V, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = StaticImport;
    ryo_language::fills! {
        method StaticImportItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
        ) {
            let words = self.views.words(words, file.scratch);
            self.reader.static_import_rows(&file.tree, &words, rows);
        }
    }
}
