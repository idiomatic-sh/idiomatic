//! Construct this worker's `static_import` reader.
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::WriteNames;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl WriteNames + Send + Sync + 'static,
) -> impl for<'a> FillItem<
    Instruments = I,
    Relation = ryo_language::StaticImport,
    File<'a> = GoFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::StaticImportItem::new(instruments, reader)
}
