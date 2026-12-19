//! Construct the component behind its contract.
use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::SelectServicePort;
use super::service::SelectService;
use crate::typing::concepts::condition_typing::interface::ConditionTypingServicePort;
use crate::typing::concepts::resolve::interface::ResolveServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub fn new(
    checks: impl ChecksServicePort,
    instruments: impl Instruments,
    sources: impl ResolveServicePort,
    conditions: impl ConditionTypingServicePort,
) -> impl SelectServicePort {
    SelectService::new(checks, instruments, sources, conditions)
}
