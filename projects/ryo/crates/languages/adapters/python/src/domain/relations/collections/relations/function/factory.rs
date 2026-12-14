//! Construct the worker's `function` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    instruments: I,
    nodes: G,
) -> impl for<'a> ryo_language::KeyedFillItem<
    Instruments = I,
    Relation = ryo_language::Function,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
{
    super::item::FunctionItem::new(instruments, nodes)
}
