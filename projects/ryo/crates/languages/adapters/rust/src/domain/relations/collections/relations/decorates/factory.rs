//! Construct this worker's `decorates` reader.
use super::item::DecoratesItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::Decorates;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl ReferencesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Decorates, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DecoratesItem::new(instruments, writer)
}
