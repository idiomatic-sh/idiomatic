//! Construct the worker's `static_import` reader.
use super::item::StaticImportItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::name_facts::interface::WriteNameFacts;
use crate::domain::node::interface::NodeServicePort;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, StaticImport};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, W>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    writer: W,
) -> impl for<'a> FillItem<Instruments = I, Relation = StaticImport, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    W: WriteNameFacts + Send + Sync + 'static,
{
    StaticImportItem::new(spelling, instruments, nodes, writer)
}
