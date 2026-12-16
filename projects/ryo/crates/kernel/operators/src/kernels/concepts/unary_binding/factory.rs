//! Install the worker's unary dependencies before any file is opened.
use super::interface::UnaryBindingServicePort;
use super::service::UnaryBindingService;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Configure single-source operations for the worker.
pub fn new<I, W>(
    kit: I,
    words: W,
    groups: impl RowGroupsServicePort + ProjectionBindingServicePort + Clone + Send + Sync,
    graph: impl GraphIndexBindingServicePort + Clone + Send + Sync,
) -> impl UnaryBindingServicePort<Kit = I, Groups: ProjectionBindingServicePort>
+ BindingWordsServicePort<Words = W>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    W: InternServicePort,
{
    UnaryBindingService::new(kit, words, groups, graph)
}
