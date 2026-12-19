//! Construct this worker's `inherits` reader.
use super::item::InheritsItem;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Inherits;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl DeclarationsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Inherits, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    InheritsItem::new(instruments, writer)
}
