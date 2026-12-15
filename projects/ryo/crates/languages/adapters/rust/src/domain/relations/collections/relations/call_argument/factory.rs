//! Construct this worker's `call_argument` reader.
use super::item::CallArgumentItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::{CallArgument, FillItem, Instruments};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl ReferencesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = CallArgument, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CallArgumentItem::new(instruments, writer)
}
