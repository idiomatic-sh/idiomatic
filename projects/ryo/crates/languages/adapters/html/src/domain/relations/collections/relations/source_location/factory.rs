//! Construct the worker's `source_location` reader.
use super::item::SourceLocationItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlFile;
use ryo_language::{FillItem, Instruments, SourceLocation};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<I> + Send + Sync + 'static,
) -> impl for<'f> FillItem<Instruments = I, Relation = SourceLocation, File<'f> = HtmlFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SourceLocationItem::new(instruments, view)
}
