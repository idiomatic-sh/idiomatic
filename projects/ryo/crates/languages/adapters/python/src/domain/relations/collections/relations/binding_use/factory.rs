//! Construct the worker's `binding_use` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    bindings: std::sync::Arc<W>,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::BindingUse,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::binding_facts::interface::BindingFactsServicePort + Send + Sync + 'static,
{
    super::item::BindingUseItem::new(instruments, bindings)
}
