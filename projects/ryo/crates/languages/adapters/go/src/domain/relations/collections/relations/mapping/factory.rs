//! Construct this worker's `mapping` reader.
use super::item::MappingItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::module_lines::interface::ModuleLinesServicePort;
use ryo_language::{FillItem, Instruments, Mapping};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    lines: impl ModuleLinesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Mapping, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    MappingItem::new(instruments, lines)
}
