//! Construct the worker's raw format projection.
use super::interface::RawFormatServicePort;
use super::service::RawFormatService;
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
) -> impl RawFormatServicePort<Nodes = N> + Send + Sync + 'static
where
    N: NodeServicePort + Send + Sync + 'static,
{
    RawFormatService::new(lookup, spelling, nodes, instruments)
}
