//! Construct the worker's `standard_library_import` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StandardLibraryImport,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::standard_library::interface::WriteStandardLibrary + Send + Sync + 'static,
{
    super::item::StandardLibraryImportItem::new(instruments, writer)
}
