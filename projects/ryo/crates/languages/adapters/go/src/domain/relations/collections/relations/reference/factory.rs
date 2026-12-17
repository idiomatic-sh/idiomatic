//! Construct this worker's `reference` reader.

use super::item::ReferenceItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::slots::interface::SlotsServicePort;
use ryo_language::Instruments;
use ryo_language::Reference;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl SlotsServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Reference>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ReferenceItem::new(instruments, reader)
}
