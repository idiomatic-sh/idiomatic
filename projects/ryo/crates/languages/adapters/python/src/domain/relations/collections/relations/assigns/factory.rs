//! Construct the worker's `assigns` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    instruments: I,
    nodes: G,
    children: impl crate::domain::node_categories::interface::NodeCategoriesServicePort
    + Send
    + Sync
    + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Assigns,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
{
    super::item::AssignsItem::new(instruments, nodes, children)
}
