//! Construct the worker's expression types projection.
use super::interface::ExpressionTypesServicePort;
use super::service::ExpressionTypesService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;

/// Bind syntax access and recording once per worker.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl ExpressionTypesServicePort + Send + Sync + 'static {
    ExpressionTypesService::new(spelling, nodes, instruments)
}
