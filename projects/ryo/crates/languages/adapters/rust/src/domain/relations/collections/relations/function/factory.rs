//! Construct this worker's `function` reader.
use super::item::FunctionItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::scopes::interface::WriteScopes;
use ryo_language::{FillItem, Function, Instruments};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl WriteScopes + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Function, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FunctionItem::new(instruments, writer)
}
