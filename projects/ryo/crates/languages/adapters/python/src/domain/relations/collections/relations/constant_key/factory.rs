//! Construct the worker's `constant_key` reader.
use super::item::ConstantKeyItem;
use crate::domain::key_facts::interface::KeyFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::types::IndexedFile;
use ryo_language::{ConstantKey, Instruments, KeyedFillItem};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    instruments: I,
    nodes: G,
    keys: impl KeyFactsServicePort + Send + Sync + 'static,
) -> impl for<'a> KeyedFillItem<Instruments = I, Relation = ConstantKey, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    ConstantKeyItem::new(instruments, nodes, keys)
}
