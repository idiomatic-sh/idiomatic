//! Construct this worker's `expression_shape` reader.
use super::item::ExpressionShapeItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::rust_shapes::interface::RustShapesServicePort;
use ryo_language::{Cells, ElementReads, ExpressionShape, FillItem, Instruments};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort + Send + Sync + 'static,
    shapes: impl RustShapesServicePort + Send + Sync + 'static,
    elements: impl ElementReads + Send + Sync + 'static,
    cells: impl Cells + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ExpressionShape, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ExpressionShapeItem::new(instruments, view, shapes, elements, cells)
}
