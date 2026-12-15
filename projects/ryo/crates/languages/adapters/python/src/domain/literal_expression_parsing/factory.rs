//! Construct the worker's literal expression parsing projection.

use super::interface::LiteralExpressionParsingServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new<N>(
    lookup: impl ryo_language::TreeLookup,
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    nodes: N,
    instruments: impl ryo_language::Instruments,
) -> impl LiteralExpressionParsingServicePort<Nodes = N> + Send + Sync + 'static
where
    N: NodeServicePort + Send + Sync + 'static,
{
    super::service::LiteralExpressionParsingService::new(lookup, spelling, nodes, instruments)
}
