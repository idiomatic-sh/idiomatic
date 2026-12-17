//! Construct this worker's `resolves` reader.

use super::item::ResolvesItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::specs::interface::SpecsServicePort;
use ryo_language::Instruments;
use ryo_language::Resolves;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl SpecsServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Resolves>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ResolvesItem::new(instruments, reader)
}
