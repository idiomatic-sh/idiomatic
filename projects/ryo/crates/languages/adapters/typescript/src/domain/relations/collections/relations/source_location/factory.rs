//! Construct the worker's `source_location` reader.
use super::item::SourceLocationItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::interface::ModelServicePort;
use ryo_language::{FillItem, Instruments, SourceLocation};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    model: impl ModelServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = SourceLocation, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SourceLocationItem::new(instruments, views, model)
}
