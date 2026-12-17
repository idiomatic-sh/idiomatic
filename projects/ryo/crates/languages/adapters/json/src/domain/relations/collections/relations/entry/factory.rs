//! Construct the worker's `entry` reader.
use super::item::EntryItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::JsonFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Entry;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    values: impl WalkedValuesServicePort<I>,
) -> impl for<'f> FillBindingServicePort<Instruments = I, Relation = Entry, File<'f> = JsonFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    EntryItem::new(instruments, view, values)
}
