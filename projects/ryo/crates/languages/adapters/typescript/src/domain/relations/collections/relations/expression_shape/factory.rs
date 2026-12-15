//! Construct the worker's `expression_shape` reader.
use super::item::ExpressionShapeItem;
use crate::domain::expression_shapes::interface::ExpressionShapesServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{ExpressionShape, FillItem, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    shapes: impl ExpressionShapesServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = ExpressionShape, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ExpressionShapeItem::new(instruments, shapes)
}
