//! Construct the literal facts component for one worker.

/// Select the literal projection for this grammar.
pub(crate) const fn new<I, G, V>(
    spelling: V,
    nodes: G,
    kit: I,
) -> super::service::LiteralWriter<I, G, V>
where
    V: crate::domain::model_names::interface::NameBatchServicePort,
{
    super::service::LiteralWriter::new(spelling, nodes, kit)
}
