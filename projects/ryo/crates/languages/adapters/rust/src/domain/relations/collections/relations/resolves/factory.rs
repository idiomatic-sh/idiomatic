//! Construct this worker's `resolves` reader.
use super::item::ResolvesItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::resolutions::interface::ResolutionsServicePort;
use ryo_language::Instruments;
use ryo_language::Resolves;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl ResolutionsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Resolves, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ResolvesItem::new(instruments, writer)
}
