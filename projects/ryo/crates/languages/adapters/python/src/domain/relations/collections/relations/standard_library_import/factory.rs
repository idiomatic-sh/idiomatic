//! Construct the worker's `standard_library_import` reader.
use super::item::StandardLibraryImportItem;
use crate::domain::model_view::types::PythonFile;
use crate::domain::standard_library::interface::WriteStandardLibraryServicePort;
use ryo_language::Instruments;
use ryo_language::StandardLibraryImport;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = StandardLibraryImport,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: WriteStandardLibraryServicePort + Send + Sync + 'static,
{
    StandardLibraryImportItem::new(instruments, writer)
}
