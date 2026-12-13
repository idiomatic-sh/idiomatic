//! Positive, platform-independent standard-library membership for real imports.
use crate::domain::relations::types::PythonFile;
use crate::domain::standard_library::interface::{StandardLibrary as _, WriteStandardLibrary as _};
use crate::domain::standard_library::service::StandardLibraryService;

/// Reads only requested import aliases; membership is attached to the current
/// file model's configured Python target, not the process running the worker.
pub(crate) struct StandardLibraryImportItem<I>(core::marker::PhantomData<I>);

// The engine fills `standard-library-import` from the walked file: every row of the file, once.
ryo_language::fills! {
    StandardLibraryImportItem<I> => ryo_language::StandardLibraryImport, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        StandardLibraryService.writer(kit).standard_library_import_rows(&file.syntax, file.target, &mut file.buffers.text, words, rows);
    }
}
