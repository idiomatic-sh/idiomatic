//! Construct the worker's expression shapes projection.

use super::interface::ExpressionShapesServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl ExpressionShapesServicePort + Send + Sync + 'static {
    super::service::ExpressionShapesService::new(nodes, instruments)
}
