//! Construct this worker's `assigns` reader.
use super::item::AssignsItem;
use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::types::GoFile;
use ryo_language::{Assigns, FillItem, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl Definitions + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Assigns, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AssignsItem::new(instruments, reader)
}
