//! Construct this worker's `comment` reader.
use crate::domain::file_view::interface::FillItem;
use crate::domain::go_names::interface::GoNames;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl GoNames + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::Comment>
where
    I: ryo_language::Instruments,
{
    super::item::CommentItem::new(instruments, reader)
}
