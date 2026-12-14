//! Construct the worker's `binding_resolution` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    bindings: std::sync::Arc<W>,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::BindingResolution,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::binding_facts::interface::BindingFactsServicePort + Send + Sync + 'static,
{
    super::item::BindingResolutionItem::new(instruments, bindings)
}
