//! Construct the worker's `entry` reader.
use super::item::EntryItem;
use crate::domain::file_view::types::TomlFile;
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Entry;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    values: impl WalkedValuesServicePort<I>,
    walked: impl WalkedDocumentsServicePort<I>,
) -> impl for<'f> FillBindingServicePort<Instruments = I, Relation = Entry, File<'f> = TomlFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    EntryItem::new(instruments, values, walked)
}
