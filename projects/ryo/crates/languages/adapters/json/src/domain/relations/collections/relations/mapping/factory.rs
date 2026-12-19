//! Construct the worker's `mapping` reader.
use super::item::MappingItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::JsonFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Instruments;
use ryo_language::Mapping;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    values: impl WalkedValuesServicePort<I>,
) -> impl for<'f> FillBindingServicePort<Instruments = I, Relation = Mapping, File<'f> = JsonFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    MappingItem::new(instruments, view, values)
}
