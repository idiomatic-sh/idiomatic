//! Construct the literal facts component for one worker.
use super::service::LiteralWriter;
use crate::domain::model_names::interface::NameBatchServicePort;

/// Select the literal projection for this grammar.
pub(crate) const fn new<I, G, V>(spelling: V, nodes: G, kit: I) -> LiteralWriter<I, G, V>
where
    V: NameBatchServicePort,
{
    LiteralWriter::new(spelling, nodes, kit)
}
