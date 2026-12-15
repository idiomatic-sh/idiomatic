//! Construct the worker's `comment` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, A>(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    instruments: I,
    nodes: G,
    layout: A,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Comment,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    A: crate::domain::layout_facts::interface::LayoutFactsServicePort + Send + Sync + 'static,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
{
    super::item::CommentItem::new(spelling, instruments, nodes, layout)
}
