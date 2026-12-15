//! Construct the worker's `comment` reader.
use super::item::CommentItem;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::types::IndexedFile;
use ryo_language::{Comment, FillItem, Instruments};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, A>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    layout: A,
) -> impl for<'a> FillItem<Instruments = I, Relation = Comment, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    A: LayoutFactsServicePort + Send + Sync + 'static,
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    CommentItem::new(spelling, instruments, nodes, layout)
}
