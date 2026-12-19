//! Construct the component behind its contract.
use crate::typing::concepts::resolve::interface::ResolveServicePort;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::PatternTypingServicePort;
use super::service::PatternTypingService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub fn new(
    checks: impl ChecksServicePort,
    resolve: impl ResolveServicePort,
    instruments: impl Instruments,
) -> impl PatternTypingServicePort {
    PatternTypingService::new(checks, resolve, instruments)
}
