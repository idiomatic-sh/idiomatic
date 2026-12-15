//! Construct this worker's `source_location` reader.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::model::interface::ModelServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort + Send + Sync + 'static,
    lines: impl ModelServicePort + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Send + Sync + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::SourceLocation,
    File<'a> = crate::domain::file_view::types::FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SourceLocationItem::new(instruments, view, lines, elements, cells)
}
