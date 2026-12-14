//! Construct this worker's `source_location` reader.
use crate::domain::file_view::types::GoFile;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'a> FillItem<
    Instruments = I,
    Relation = ryo_language::SourceLocation,
    File<'a> = GoFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SourceLocationItem::new(instruments)
}
