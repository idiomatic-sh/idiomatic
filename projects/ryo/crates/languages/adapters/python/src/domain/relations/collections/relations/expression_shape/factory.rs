//! Construct the worker's `expression_shape` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    facts: impl crate::domain::shape_facts::interface::ShapeFacts + Send + Sync + 'static,
    instruments: I,
    writer: W,
) -> impl for<'a> ryo_language::KeyedFillItem<
    Instruments = I,
    Relation = ryo_language::ExpressionShape,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::expression_shapes::interface::ExpressionShapesServicePort
        + Send
        + Sync
        + 'static,
{
    super::item::ExpressionShapeItem::new(facts, instruments, writer)
}
