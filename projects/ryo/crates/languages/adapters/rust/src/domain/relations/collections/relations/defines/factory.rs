//! Construct this worker's `defines` reader.
use super::item::DefinesItem;
use crate::domain::declarations::interface::WriteDeclarations;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Defines, FillItem, Instruments};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl WriteDeclarations + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Defines, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DefinesItem::new(instruments, writer)
}
