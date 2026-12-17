//! Construct the worker's `expression_shape` reader.
use super::item::ExpressionShapeItem;
use crate::domain::expression_shapes::interface::ExpressionShapesServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::shape_facts::interface::ShapeFactsServicePort;
use ryo_language::ExpressionShape;
use ryo_language::Instruments;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    facts: impl ShapeFactsServicePort + Send + Sync + 'static,
    instruments: I,
    writer: W,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = ExpressionShape,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: ExpressionShapesServicePort + Send + Sync + 'static,
{
    ExpressionShapeItem::new(facts, instruments, writer)
}
