//! Positive, platform-independent standard-library membership for real imports.
use crate::domain::standard_library::interface::WriteStandardLibrary;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, StandardLibraryImport};

/// Reads only requested import aliases; membership is attached to the current
/// file model's configured Python target, not the process running the worker.
pub(super) struct StandardLibraryImportItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> StandardLibraryImportItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: Instruments, W: WriteStandardLibrary> FillItem for StandardLibraryImportItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = StandardLibraryImport;
    ryo_language::fills! {
        method StandardLibraryImportItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::StandardLibraryImportRow>,
        ) {
            self.writer.standard_library_import_rows(&file.syntax, file.target, &mut file.buffers.text, words, rows);
        }
    }
}
