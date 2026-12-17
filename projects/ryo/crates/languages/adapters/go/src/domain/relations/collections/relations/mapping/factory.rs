//! Construct this worker's `mapping` reader.

use super::item::MappingItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::module_lines::interface::ModuleLinesServicePort;
use ryo_language::Instruments;
use ryo_language::Mapping;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl GoNamesServicePort + Send + Sync + 'static,
    lines: impl ModuleLinesServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Mapping>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    MappingItem::new(instruments, lines, reader)
}
