//! Construct the worker's `token_link` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, N, L, A>(
    instruments: I,
    nodes: G,
    names: N,
    links: L,
    layout: A,
) -> impl for<'a> ryo_language::KeyedFillItem<
    Instruments = I,
    Relation = ryo_language::TokenLink,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    A: crate::domain::layout_facts::interface::LayoutFactsServicePort + Send + Sync + 'static,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
    N: crate::domain::model_names::interface::ModelNames + Send + Sync + 'static,
    L: crate::domain::token_links::interface::TokenLinksServicePort + Send + Sync + 'static,
{
    super::item::TokenLinkItem::new(instruments, nodes, names, links, layout)
}
