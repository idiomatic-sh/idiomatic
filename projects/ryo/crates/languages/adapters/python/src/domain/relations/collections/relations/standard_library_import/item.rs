//! Positive, platform-independent standard-library membership for real imports.
use crate::domain::model_view::types::PythonWalk;

/// Reads only requested import aliases; membership is attached to the current
/// file model's configured Python target, not the process running the worker.
pub(crate) struct StandardLibraryImportItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> StandardLibraryImportItem<I, W> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    W: crate::domain::standard_library::interface::WriteStandardLibrary,
> crate::domain::model_view::interface::PythonFill<I> for StandardLibraryImportItem<I, W>
{
    type Relation = ryo_language::StandardLibraryImport;
    ryo_language::fills! {
        bound StandardLibraryImportItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::StandardLibraryImportRow>,
        ) {
            self.writer.standard_library_import_rows(&file.syntax, file.target, &mut file.buffers.text, words, rows);
        }
    }
}
