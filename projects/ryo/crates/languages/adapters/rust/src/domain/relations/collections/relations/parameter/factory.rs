//! Construct this worker's `parameter` reader.
use super::item::ParameterItem;
use crate::domain::bindings::interface::WriteBindings;
use crate::domain::file_view::types::FileParts;
use ryo_language::{FillItem, Instruments, Parameter};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl WriteBindings + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Parameter, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ParameterItem::new(instruments, writer)
}
