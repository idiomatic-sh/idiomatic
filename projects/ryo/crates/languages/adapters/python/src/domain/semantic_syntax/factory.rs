//! Construct the worker's semantic syntax projection.

use super::interface::SemanticSyntaxServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl SemanticSyntaxServicePort + Send + Sync + 'static {
    super::service::SemanticSyntaxService::new(spelling, nodes, instruments)
}
