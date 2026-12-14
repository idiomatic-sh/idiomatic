//! Construct the worker's `expression_shape` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, W>(
    instruments: I,
    nodes: G,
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
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
    W: crate::domain::expression_shapes::interface::ExpressionShapesServicePort
        + Send
        + Sync
        + 'static,
{
    super::item::ExpressionShapeItem::new(instruments, nodes, writer)
}
