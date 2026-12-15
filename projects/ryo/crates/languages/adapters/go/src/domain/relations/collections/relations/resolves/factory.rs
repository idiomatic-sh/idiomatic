//! Construct this worker's `resolves` reader.
use super::item::ResolvesItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::specs::interface::SpecsServicePort;
use ryo_language::{FillItem, Instruments, Resolves};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl SpecsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Resolves, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ResolvesItem::new(instruments, views, reader)
}
