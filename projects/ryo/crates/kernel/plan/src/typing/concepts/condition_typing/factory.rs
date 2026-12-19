//! Construct the component behind its contract.
use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::ConditionTypingServicePort;
use super::service::ConditionTypingService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub fn new(
    checks: impl ChecksServicePort,
    instruments: impl Instruments,
) -> impl ConditionTypingServicePort {
    ConditionTypingService::new(checks, instruments)
}
