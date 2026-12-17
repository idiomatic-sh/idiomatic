//! Construct this worker's `annotates` reader.

use super::item::AnnotatesItem;
use crate::domain::definitions::interface::DefinitionsServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::Annotates;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl DefinitionsServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Annotates>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AnnotatesItem::new(instruments, reader)
}
