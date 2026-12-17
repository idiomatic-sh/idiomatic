//! Construct the worker's `call_argument` reader.
use super::item::CallArgumentItem;
use crate::domain::call_argument_reader::interface::CallArgumentReaderServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::CallArgument;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    arguments: impl CallArgumentReaderServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = CallArgument,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CallArgumentItem::new(instruments, arguments)
}
