//! Construct the component behind its contract.
use super::interface::ReachabilityServicePort;
use super::service::ReachabilityService;
use crate::passes::concepts::expressions::interface::ExpressionsServicePort;
use instrumentation::Instruments;

/// Bind the caller's recorder and immediate dependencies.
pub(crate) fn new(
    instruments: impl Instruments,
    expressions: impl ExpressionsServicePort + Clone,
) -> impl ReachabilityServicePort + Clone {
    ReachabilityService::new(instruments, expressions)
}
