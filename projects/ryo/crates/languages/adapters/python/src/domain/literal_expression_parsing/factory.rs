//! Construct the worker's literal expression parsing projection.
use super::interface::LiteralExpressionParsingServicePort;
use super::service::LiteralExpressionParsingService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
use ryo_language::TreeLookupServicePort as TreeLookup;

/// Bind syntax access and recording once per worker.
pub(crate) fn new<N>(
    lookup: impl TreeLookup,
    spelling: impl NameBatchServicePort,
    nodes: N,
    instruments: impl Instruments,
) -> impl LiteralExpressionParsingServicePort<Nodes = N> + Send + Sync + 'static
where
    N: NodeServicePort + Send + Sync + 'static,
{
    LiteralExpressionParsingService::new(lookup, spelling, nodes, instruments)
}
