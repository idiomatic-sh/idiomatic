//! Construct this worker's `defines` reader.
use super::item::DefinesItem;
use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::{Defines, FillItem, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl Definitions + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Defines, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DefinesItem::new(instruments, views, reader)
}
