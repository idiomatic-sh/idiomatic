//! Construct this worker's `annotates` reader.
use crate::domain::definitions::interface::Definitions;
use crate::domain::file_view::interface::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl Definitions + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::Annotates>
where
    I: ryo_language::Instruments,
{
    super::item::AnnotatesItem::new(instruments, reader)
}
