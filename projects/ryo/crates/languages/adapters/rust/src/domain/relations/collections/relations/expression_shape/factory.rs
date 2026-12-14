//! Construct this worker's `expression_shape` reader.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::rust_shapes::interface::RustShapes;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort + Send + Sync + 'static,
    shapes: impl RustShapes + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Send + Sync + 'static,
    classes: impl ryo_language::Shapes + Send + Sync + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::ExpressionShape,
    File<'a> = crate::domain::file_view::types::FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ExpressionShapeItem::new(instruments, view, shapes, elements, cells, classes)
}
