//! Construct this worker's `syntax_error` reader.
use crate::domain::file_view::interface::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(instruments: I) -> impl FillItem<I, Relation = ryo_language::SyntaxError>
where
    I: ryo_language::Instruments,
{
    super::item::SyntaxErrorItem::new(instruments)
}
