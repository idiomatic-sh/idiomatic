//! Construct the component behind its contract.
use crate::typing::concepts::resolve::interface::ResolveServicePort;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::GroupingServicePort;
use super::service::GroupingService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub fn new(
    checks: impl ChecksServicePort,
    resolve: impl ResolveServicePort,
    instruments: impl Instruments,
) -> impl GroupingServicePort {
    GroupingService::new(checks, resolve, instruments)
}
