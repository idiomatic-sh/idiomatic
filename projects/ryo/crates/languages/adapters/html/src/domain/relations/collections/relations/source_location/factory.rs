//! Construct the worker's `source_location` reader.
use super::item::SourceLocationItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlFile;
use ryo_language::Instruments;
use ryo_language::SourceLocation;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<I> + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = SourceLocation,
    File<'f> = HtmlFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SourceLocationItem::new(instruments, view)
}
