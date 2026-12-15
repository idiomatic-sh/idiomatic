//! Construct the worker's `static_call` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    instruments: I,
    nodes: G,
    children: impl crate::domain::node_categories::interface::NodeCategoriesServicePort
    + Send
    + Sync
    + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StaticCall,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
{
    super::item::StaticCallItem::new(spelling, instruments, nodes, children)
}
