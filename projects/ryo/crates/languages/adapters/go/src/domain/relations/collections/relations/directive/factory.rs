//! Construct this worker's `directive` reader.
use crate::domain::file_view::interface::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(instruments: I) -> impl FillItem<I, Relation = ryo_language::Directive>
where
    I: ryo_language::Instruments,
{
    super::item::DirectiveItem::new(instruments)
}
