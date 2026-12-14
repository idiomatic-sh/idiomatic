//! Construct this worker's `reference` reader.
use crate::domain::file_view::interface::FillItem;
use crate::domain::slots::interface::Slots;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl Slots + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::Reference>
where
    I: ryo_language::Instruments,
{
    super::item::ReferenceItem::new(instruments, reader)
}
