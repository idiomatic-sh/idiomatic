//! Construct the type facts component for one worker.

/// Bind expressions to the worker's syntax reader.
pub(crate) const fn new<I, G>(nodes: G, kit: I) -> super::service::TypeFactsService<I, G>
where
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
{
    super::service::TypeFactsService::new(nodes, kit)
}
