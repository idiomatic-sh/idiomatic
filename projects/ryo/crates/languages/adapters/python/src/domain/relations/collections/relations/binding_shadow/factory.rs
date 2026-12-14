//! Construct the worker's `binding_shadow` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    bindings: std::sync::Arc<W>,
    keyed: std::sync::Arc<K>,
) -> impl for<'a> ryo_language::KeyedFillItem<
    Instruments = I,
    Relation = ryo_language::BindingShadow,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::binding_facts::interface::BindingFactsServicePort + Send + Sync + 'static,
    K: crate::domain::keyed_rows::interface::KeyedRowsServicePort + Send + Sync + 'static,
{
    super::item::BindingShadowItem::new(instruments, bindings, keyed)
}
