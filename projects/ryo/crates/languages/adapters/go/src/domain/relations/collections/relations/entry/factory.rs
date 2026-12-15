//! Construct this worker's `entry` reader.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    lines: impl crate::domain::module_lines::interface::ModuleLinesServicePort + Send + Sync + 'static,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl GoNamesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Entry, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::EntryItem::new(instruments, lines, views, reader)
}
