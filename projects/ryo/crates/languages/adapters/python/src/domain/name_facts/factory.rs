//! Bind Python name handling to this worker's syntax and spelling policies.
use super::interface::NameFactsServicePort;
use super::service::NameFactsService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;

/// Share one policy for dotted names, argument names and parameter positions.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl NameFactsServicePort + Send + Sync + 'static {
    NameFactsService::new(spelling, nodes, instruments)
}
