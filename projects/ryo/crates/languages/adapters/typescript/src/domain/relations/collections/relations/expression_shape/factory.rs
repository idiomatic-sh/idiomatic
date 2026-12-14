//! Construct the worker's `expression_shape` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    shapes: impl crate::domain::expression_shapes::interface::ExpressionShapesServicePort<
        Instruments = I,
    >,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::ExpressionShape,
    File<'f> = crate::domain::file_view::types::TypeScriptFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ExpressionShapeItem::new(instruments, shapes)
}
