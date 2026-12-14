//! Construct this worker's `resolves` reader.
use crate::domain::file_view::interface::FillItem;
use crate::domain::specs::interface::WriteResolutions;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl WriteResolutions + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::Resolves>
where
    I: ryo_language::Instruments,
{
    super::item::ResolvesItem::new(instruments, reader)
}
