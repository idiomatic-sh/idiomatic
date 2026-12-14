//! Construct this worker's `assigns` reader.
use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::interface::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl Definitions + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::Assigns>
where
    I: ryo_language::Instruments,
{
    super::item::AssignsItem::new(instruments, reader)
}
