//! Construct the worker's `source_location` reader.
use super::item::SourceLocationItem;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, SourceLocation};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, A>(
    instruments: I,
    nodes: G,
    layout: A,
) -> impl for<'a> FillItem<Instruments = I, Relation = SourceLocation, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    A: LayoutFactsServicePort + Send + Sync + 'static,
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    SourceLocationItem::new(instruments, nodes, layout)
}
