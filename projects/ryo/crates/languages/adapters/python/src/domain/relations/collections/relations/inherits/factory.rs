//! Construct the worker's `inherits` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    instruments: I,
    nodes: G,
) -> impl for<'a> ryo_language::KeyedFillItem<
    Instruments = I,
    Relation = ryo_language::Inherits,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
{
    super::item::InheritsItem::new(spelling, instruments, nodes)
}
