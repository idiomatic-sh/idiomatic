//! Construct the worker's `source_location` reader.
use super::item::SourceLocationItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlFile;
use ryo_language::{FillItem, Instruments, SourceLocation};

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = SourceLocation, File<'f> = TomlFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SourceLocationItem::new(instruments, view)
}
