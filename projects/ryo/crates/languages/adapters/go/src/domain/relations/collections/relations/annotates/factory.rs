//! Construct this worker's `annotates` reader.
use super::item::AnnotatesItem;
use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::{Annotates, FillItem, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl Definitions + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Annotates, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AnnotatesItem::new(instruments, views, reader)
}
