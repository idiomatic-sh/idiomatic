//! Positive, platform-independent standard-library membership for real imports.
use crate::domain::model_view::types::PythonFile;
use crate::domain::standard_library::interface::{
    StandardImportServicePort as _, WriteStandardLibraryServicePort,
};
use ryo_language::StandardLibraryImport;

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

ryo_language::fills! {
    StandardLibraryImportItem<I, W: WriteStandardLibraryServicePort> => StandardLibraryImport, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Output::from((&owner.writer,rows)).standard_library_import_rows(&file.syntax, file.target, &mut file.buffers.text, words);
        }
}
