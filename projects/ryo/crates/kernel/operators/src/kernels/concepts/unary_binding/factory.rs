//! Install the worker's unary dependencies before any file is opened.
use super::interface::UnaryBindingServicePort;
use super::service::UnaryBindingService;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Configure single-source operations for the worker.
pub fn new(
    kit: impl Instruments,
    words: impl InternServicePort,
    groups: impl RowGroupsServicePort + ProjectionBindingServicePort + Clone + Send + Sync,
    graph: impl GraphIndexBindingServicePort + Clone + Send + Sync,
) -> impl UnaryBindingServicePort + Clone + Send + Sync {
    UnaryBindingService::new(kit, words, groups, graph)
}
