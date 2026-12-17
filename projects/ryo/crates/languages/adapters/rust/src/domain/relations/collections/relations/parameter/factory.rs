//! Construct this worker's `parameter` reader.
use super::item::ParameterItem;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Instruments;
use ryo_language::Parameter;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl BindingsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Parameter, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ParameterItem::new(instruments, writer)
}
