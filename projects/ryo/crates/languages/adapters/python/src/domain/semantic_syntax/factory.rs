//! Construct the worker's semantic syntax projection.

use super::interface::SemanticSyntaxServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl SemanticSyntaxServicePort + Send + Sync + 'static {
    super::service::EmbeddedExpressionWriter { instruments, nodes }
}
