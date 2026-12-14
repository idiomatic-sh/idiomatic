//! Construct this worker's `directive` reader.
use crate::domain::file_view::types::GoFile;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Directive, File<'a> = GoFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::DirectiveItem::new(instruments)
}
