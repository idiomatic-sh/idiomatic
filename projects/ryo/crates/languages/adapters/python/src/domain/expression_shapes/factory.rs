//! Construct the worker's expression shapes projection.
use super::interface::ExpressionShapesServicePort;
use super::service::ExpressionShapesService;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl ExpressionShapesServicePort + Send + Sync + 'static {
    ExpressionShapesService::new(nodes, instruments)
}
