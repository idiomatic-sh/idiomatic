//! Construct the worker's `identifier` reader.
use super::item::IdentifierItem;
use crate::domain::node::interface::WriteNode;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Identifier, Instruments};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    instruments: I,
    nodes: G,
) -> impl for<'a> FillItem<Instruments = I, Relation = Identifier, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    G: WriteNode + Send + Sync + 'static,
{
    IdentifierItem::new(instruments, nodes)
}
