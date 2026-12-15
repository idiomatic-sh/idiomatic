//! Construct this worker's `mapping` reader.
use crate::domain::file_view::types::GoFile;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    lines: impl crate::domain::module_lines::interface::ModuleLinesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Mapping, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::MappingItem::new(instruments, lines)
}
