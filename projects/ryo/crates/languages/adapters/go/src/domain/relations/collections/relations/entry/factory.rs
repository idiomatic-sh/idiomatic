//! Construct this worker's `entry` reader.
use super::item::EntryItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::module_lines::interface::ModuleLinesServicePort;
use ryo_language::{Entry, FillItem, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    lines: impl ModuleLinesServicePort + Send + Sync + 'static,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl GoNamesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Entry, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    EntryItem::new(instruments, lines, views, reader)
}
