//! Construct the component behind its contract.
use super::interface::CallsServicePort;
use super::service::CallsService;
use crate::typing::concepts::graph::interface::GraphServicePort;
use crate::typing::concepts::grouping::interface::GroupingServicePort;
use crate::typing::concepts::patterns::interface::PatternsServicePort;
use crate::typing::concepts::reshape::interface::ReshapeServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(
    instruments: &impl Instruments,
    graph: impl GraphServicePort,
    grouping: impl GroupingServicePort,
    patterns: impl PatternsServicePort,
    reshape: impl ReshapeServicePort,
) -> impl CallsServicePort {
    CallsService::new(instruments, graph, grouping, patterns, reshape)
}
