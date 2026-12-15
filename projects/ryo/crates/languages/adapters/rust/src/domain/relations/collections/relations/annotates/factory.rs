//! Construct this worker's `annotates` reader.
use super::item::AnnotatesItem;
use crate::domain::bindings::interface::WriteBindings;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Annotates, FillItem, Instruments};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl WriteBindings + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Annotates, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AnnotatesItem::new(instruments, writer)
}
