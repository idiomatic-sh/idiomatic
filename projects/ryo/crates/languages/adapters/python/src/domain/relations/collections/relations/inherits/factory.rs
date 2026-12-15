//! Construct the worker's `inherits` reader.
use super::item::InheritsItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::types::IndexedFile;
use ryo_language::{Inherits, Instruments, KeyedFillItem};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = Inherits, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    InheritsItem::new(spelling, instruments, nodes)
}
