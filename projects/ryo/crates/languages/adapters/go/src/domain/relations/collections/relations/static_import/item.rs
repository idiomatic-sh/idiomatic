//! The `static_import` relation of the language: every import, by the path it imports. Its binding is the name it gives the package;
//! an import without one binds the name the package declares, which the file does not say, and `import . "p"` binds every exported
//! name of `p`: each has the unknown value of that.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use crate::domain::file_view::interface::FillItem;
use crate::domain::go_names::interface::WriteNames;
use ryo_language::StaticImport;

/// The reader the `parse` contract hands the `static_import` relation to, which reads its rows from a file's tree.
pub(super) struct StaticImportItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> StaticImportItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: ryo_language::Instruments, R: WriteNames + Send + Sync + 'static> FillItem<I>
    for StaticImportItem<I, R>
{
    type Relation = StaticImport;
    ryo_language::fills! {
        method StaticImportItem, self, kit = &self.instruments;
        fn fill(
            file: &mut crate::domain::file_view::types::GoFile<'_, I>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
        ) {
            let words = FileViewService.words(words, file.scratch);
            self.reader.static_import_rows(&file.tree, &words, rows);
        }
    }
}
