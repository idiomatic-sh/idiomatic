//! Construct this worker's `reference` reader.
use super::item::ReferenceItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::{FillItem, Instruments, Reference};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl ReferencesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Reference, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ReferenceItem::new(instruments, writer)
}
