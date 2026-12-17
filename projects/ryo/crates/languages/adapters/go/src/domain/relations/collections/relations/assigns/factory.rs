//! Construct this worker's `assigns` reader.

use super::item::AssignsItem;
use crate::domain::definitions::interface::DefinitionsServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::Assigns;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl DefinitionsServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Assigns>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AssignsItem::new(instruments, reader)
}
