//! Construct the worker's `expression_type` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
    types: impl crate::domain::type_facts::interface::TypeFactsServicePort + Send + Sync + 'static,
) -> impl for<'a> ryo_language::KeyedFillItem<
    Instruments = I,
    Relation = ryo_language::ExpressionType,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::expression_types::interface::ExpressionTypesServicePort
        + Send
        + Sync
        + 'static,
{
    super::item::ExpressionTypeItem::new(instruments, writer, types)
}
