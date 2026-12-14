//! Construct this worker's `static_import` reader.

use crate::domain::imports::interface::ImportsServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl ImportsServicePort + Send + Sync + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StaticImport,
    File<'a> = crate::domain::file_view::types::FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::StaticImportItem::new(instruments, writer)
}
