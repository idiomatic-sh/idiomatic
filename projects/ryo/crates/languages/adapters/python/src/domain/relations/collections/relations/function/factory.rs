//! Construct the worker's `function` reader.
use super::item::FunctionItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::types::IndexedFile;
use ryo_language::{Function, Instruments, KeyedFillItem};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = Function, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    FunctionItem::new(spelling, instruments, nodes)
}
