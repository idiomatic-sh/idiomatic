//! Construct the component behind its contract.
use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::ResolveServicePort;
use super::service::ResolveService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub fn new(
    checks: impl ChecksServicePort,
    instruments: impl Instruments,
) -> impl ResolveServicePort {
    ResolveService::new(checks, instruments)
}
