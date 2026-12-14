//! Construct the worker's `source_location` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, A>(
    instruments: I,
    nodes: G,
    layout: A,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::SourceLocation,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    A: crate::domain::layout_facts::interface::LayoutFactsServicePort + Send + Sync + 'static,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
{
    super::item::SourceLocationItem::new(instruments, nodes, layout)
}
