//! Construct this worker's `call_argument` reader.
use crate::domain::file_view::interface::FillItem;
use crate::domain::go_names::interface::WriteNames;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl WriteNames + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::CallArgument>
where
    I: ryo_language::Instruments,
{
    super::item::CallArgumentItem::new(instruments, reader)
}
