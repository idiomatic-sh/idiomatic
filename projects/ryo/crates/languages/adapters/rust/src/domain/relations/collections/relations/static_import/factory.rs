//! Construct this worker's `static_import` reader.
use super::item::StaticImportItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::imports::interface::ImportsServicePort;
use ryo_language::Instruments;
use ryo_language::StaticImport;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl ImportsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = StaticImport,
    File<'a> = FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    StaticImportItem::new(instruments, writer)
}
