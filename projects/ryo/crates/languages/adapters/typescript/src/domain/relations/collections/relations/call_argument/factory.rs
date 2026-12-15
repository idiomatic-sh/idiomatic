//! Construct the worker's `call_argument` reader.
use super::item::CallArgumentItem;
use crate::domain::call_argument_reader::interface::CallArgumentReaderServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{CallArgument, FillItem, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    arguments: impl CallArgumentReaderServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = CallArgument, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CallArgumentItem::new(instruments, arguments)
}
