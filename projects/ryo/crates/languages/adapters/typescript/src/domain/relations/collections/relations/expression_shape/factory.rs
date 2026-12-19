//! Construct the worker's `expression_shape` reader.
use super::item::ExpressionShapeItem;
use crate::domain::expression_shapes::interface::ExpressionShapesServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::ExpressionShape;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    shapes: impl ExpressionShapesServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = ExpressionShape,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ExpressionShapeItem::new(instruments, shapes)
}
