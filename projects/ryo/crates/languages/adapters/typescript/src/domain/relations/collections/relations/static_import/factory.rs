//! Construct the worker's `static_import` reader.
use super::item::StaticImportItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::imports::interface::ImportsServicePort;
use ryo_language::Instruments;
use ryo_language::StaticImport;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    imports: impl ImportsServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = StaticImport,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    StaticImportItem::new(instruments, imports)
}
