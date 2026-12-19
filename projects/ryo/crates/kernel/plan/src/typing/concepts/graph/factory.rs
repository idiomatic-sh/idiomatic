//! Construct the component behind its contract.
use crate::typing::concepts::resolve::interface::ResolveServicePort;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::GraphServicePort;
use super::service::GraphService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub fn new(
    checks: impl ChecksServicePort,
    resolve: impl ResolveServicePort,
    instruments: impl Instruments,
) -> impl GraphServicePort {
    GraphService::new(checks, resolve, instruments)
}
