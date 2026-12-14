//! Construct this worker's `annotates` reader.
use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    reader: impl Definitions + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Annotates, File<'a> = GoFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::AnnotatesItem::new(instruments, views, reader)
}
