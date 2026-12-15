//! Construct the worker's format syntax projection.

use super::interface::FormatSyntaxServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new<N>(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    nodes: N,
    instruments: impl ryo_language::Instruments,
) -> impl FormatSyntaxServicePort<Nodes = N> + Send + Sync + 'static
where
    N: NodeServicePort + Send + Sync + 'static,
{
    super::service::FormatSyntaxService::new(spelling, nodes, instruments)
}
