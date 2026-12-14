//! Construct this worker's `function` reader.
use crate::domain::file_view::interface::FillItem;
use crate::domain::signatures::interface::WriteSignatures;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl WriteSignatures + Send + Sync + 'static,
) -> impl FillItem<I, Relation = ryo_language::Function>
where
    I: ryo_language::Instruments,
{
    super::item::FunctionItem::new(instruments, reader)
}
