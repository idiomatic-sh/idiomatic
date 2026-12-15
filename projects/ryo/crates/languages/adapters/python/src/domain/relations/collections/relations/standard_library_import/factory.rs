//! Construct the worker's `standard_library_import` reader.
use super::item::StandardLibraryImportItem;
use crate::domain::standard_library::interface::WriteStandardLibrary;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, StandardLibraryImport};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<
    Instruments = I,
    Relation = StandardLibraryImport,
    File<'a> = IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: WriteStandardLibrary + Send + Sync + 'static,
{
    StandardLibraryImportItem::new(instruments, writer)
}
