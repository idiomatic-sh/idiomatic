//! Construct this worker's `inherits` reader.
use crate::domain::file_view::interface::FillItem;
use crate::domain::go_names::interface::GoNames;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl GoNames + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::Inherits>
where
    I: ryo_language::Instruments,
{
    super::item::InheritsItem::new(instruments, reader)
}
