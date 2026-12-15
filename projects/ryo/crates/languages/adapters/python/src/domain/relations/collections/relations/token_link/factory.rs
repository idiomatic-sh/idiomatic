//! Construct the worker's `token_link` reader.
use super::item::TokenLinkItem;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::token_links::interface::TokenLinksServicePort;
use crate::types::IndexedFile;
use ryo_language::{Instruments, KeyedFillItem, TokenLink};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, L, A>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    links: L,
    layout: A,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = TokenLink, File<'a> = IndexedFile<'a, I>>
+ Send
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
