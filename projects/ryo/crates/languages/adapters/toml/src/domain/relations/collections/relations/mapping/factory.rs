//! Construct the worker's `mapping` reader.
use super::item::MappingItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlFile;
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use ryo_language::{FillItem, Instruments, Mapping};

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    walked: impl WalkedDocumentsServicePort<I>,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Mapping, File<'f> = TomlFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    MappingItem::new(instruments, walked, view)
}
