//! Construct the component behind its contract.
use crate::typing::concepts::resolve::interface::ResolveServicePort;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::CallsServicePort;
use super::service::CallsService;
use crate::typing::concepts::graph::interface::GraphServicePort;
use crate::typing::concepts::grouping::interface::GroupingServicePort;
use crate::typing::concepts::pattern_typing::interface::PatternTypingServicePort;
use crate::typing::concepts::reshape::interface::ReshapeServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub fn new(
    checks: impl ChecksServicePort,
    resolve: impl ResolveServicePort,
    instruments: impl Instruments,
    graph: impl GraphServicePort,
    grouping: impl GroupingServicePort,
    patterns: impl PatternTypingServicePort,
    reshape: impl ReshapeServicePort,
) -> impl CallsServicePort {
    CallsService::new(
        checks,
        resolve,
        instruments,
        graph,
        grouping,
        patterns,
        reshape,
    )
}
