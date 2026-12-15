//! Construct the worker's `expression_shape` reader.
use super::item::ExpressionShapeItem;
use crate::domain::expression_shapes::interface::ExpressionShapesServicePort;
use crate::domain::shape_facts::interface::ShapeFacts;
use crate::types::IndexedFile;
use ryo_language::{ExpressionShape, Instruments, KeyedFillItem};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    facts: impl ShapeFacts + Send + Sync + 'static,
    instruments: I,
    writer: W,
) -> impl for<'a> KeyedFillItem<
    Instruments = I,
    Relation = ExpressionShape,
    File<'a> = IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: ExpressionShapesServicePort + Send + Sync + 'static,
{
    ExpressionShapeItem::new(facts, instruments, writer)
}
