//! Construct the worker's format syntax projection.
use super::interface::FormatSyntaxServicePort;
use super::service::FormatSyntaxService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;

/// Bind syntax access and recording once per worker.
pub(crate) fn new<N>(
    spelling: impl NameBatchServicePort,
    nodes: N,
    instruments: impl Instruments,
) -> impl FormatSyntaxServicePort<Nodes = N> + Send + Sync + 'static
where
    N: NodeServicePort + Send + Sync + 'static,
{
    FormatSyntaxService::new(spelling, nodes, instruments)
}
