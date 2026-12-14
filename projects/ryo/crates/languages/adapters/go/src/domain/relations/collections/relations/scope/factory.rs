//! Construct this worker's `scope` reader.
use crate::domain::file_view::interface::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(instruments: I) -> impl FillItem<I, Relation = ryo_language::Scope>
where
    I: ryo_language::Instruments,
{
    super::item::ScopeItem::new(instruments)
}
