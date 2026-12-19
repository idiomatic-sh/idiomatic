//! Construct this worker's `annotates` reader.
use super::item::AnnotatesItem;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Annotates;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl BindingsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Annotates, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AnnotatesItem::new(instruments, writer)
}
