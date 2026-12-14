//! Construct this worker's `resolves` reader.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::specs::interface::WriteResolutions;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    reader: impl WriteResolutions + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Resolves, File<'a> = GoFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ResolvesItem::new(instruments, views, reader)
}
