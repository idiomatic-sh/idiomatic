//! Construct this worker's `assigns` reader.
use super::item::AssignsItem;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Assigns;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl BindingsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Assigns, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AssignsItem::new(instruments, writer)
}
