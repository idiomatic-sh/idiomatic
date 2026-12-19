//! Construct the worker's `token_link` reader.
use super::item::TokenLinkItem;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::token_links::interface::TokenLinksServicePort;
use ryo_language::Instruments;
use ryo_language::TokenLink;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, L, A>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    links: L,
    layout: A,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = TokenLink,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    A: LayoutFactsServicePort + Send + Sync + 'static,
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    L: TokenLinksServicePort + Send + Sync + 'static,
{
    TokenLinkItem::new(spelling, instruments, nodes, links, layout)
}
