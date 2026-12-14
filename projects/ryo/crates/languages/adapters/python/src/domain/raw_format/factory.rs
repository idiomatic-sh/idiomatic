//! Construct the worker's raw format projection.

use super::interface::RawFormatServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new<N>(
    nodes: N,
    instruments: impl ryo_language::Instruments,
) -> impl RawFormatServicePort<Nodes = N> + Send + Sync + 'static
where
    N: NodeServicePort + Send + Sync + 'static,
{
    super::service::RawFormatService::new(nodes, instruments)
}
