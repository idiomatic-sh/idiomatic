//! Construct the worker's `annotates` reader.
use super::item::AnnotatesItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;
use crate::types::IndexedFile;
use ryo_language::{Annotates, FillItem, Instruments};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    children: impl NodeCategoriesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Annotates, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    AnnotatesItem::new(spelling, instruments, nodes, children)
}
