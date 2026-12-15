//! Construct this worker's `inherits` reader.
use super::item::InheritsItem;
use crate::domain::declarations::interface::WriteDeclarations;
use crate::domain::file_view::types::FileParts;
use ryo_language::{FillItem, Inherits, Instruments};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl WriteDeclarations + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Inherits, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    InheritsItem::new(instruments, writer)
}
