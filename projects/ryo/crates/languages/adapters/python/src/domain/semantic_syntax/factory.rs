//! Construct the worker's semantic syntax projection.
use super::interface::SemanticSyntaxServicePort;
use super::service::SemanticSyntaxService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl SemanticSyntaxServicePort + Send + Sync + 'static {
    SemanticSyntaxService::new(spelling, nodes, instruments)
}
