//! Construct the worker's `qualified_name` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    lexical: std::sync::Arc<W>,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::QualifiedName,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::lexical_facts::interface::LexicalFactsServicePort + Send + Sync + 'static,
{
    super::item::QualifiedNameItem::new(instruments, lexical)
}
