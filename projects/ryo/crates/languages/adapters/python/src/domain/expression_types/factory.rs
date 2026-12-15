//! Construct the worker's expression types projection.

use super::interface::ExpressionTypesServicePort;
use crate::domain::node::interface::NodeServicePort;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl ExpressionTypesServicePort + Send + Sync + 'static {
    super::service::ExpressionTypesService::new(spelling, nodes, instruments)
}
