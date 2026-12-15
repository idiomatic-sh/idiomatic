//! Construct this worker's `source_location` reader.
use super::item::SourceLocationItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::model::interface::ModelServicePort;
use ryo_language::{Cells, ElementReads, FillItem, Instruments, SourceLocation};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort + Send + Sync + 'static,
    lines: impl ModelServicePort + Send + Sync + 'static,
    elements: impl ElementReads + Send + Sync + 'static,
    cells: impl Cells + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = SourceLocation, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SourceLocationItem::new(instruments, view, lines, elements, cells)
}
