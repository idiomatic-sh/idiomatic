//! Construct this worker's `reference` reader.
use super::item::ReferenceItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::slots::interface::SlotsServicePort;
use ryo_language::{FillItem, Instruments, Reference};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl SlotsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Reference, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ReferenceItem::new(instruments, views, reader)
}
