//! Construct this worker's `defines` reader.

use super::item::DefinesItem;
use crate::domain::definitions::interface::DefinitionsServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::Defines;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl DefinitionsServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Defines>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DefinesItem::new(instruments, reader)
}
