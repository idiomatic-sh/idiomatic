//! Construct this worker's `source_location` reader.

use super::item::SourceLocationItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::Instruments;
use ryo_language::SourceLocation;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<
    File<'f> = GoFile<'f>,
    Instruments = I,
    Relation = SourceLocation,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SourceLocationItem::new(instruments, views)
}
