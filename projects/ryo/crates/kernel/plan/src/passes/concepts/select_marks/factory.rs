//! Construct the component behind its contract.
use super::interface::SelectMarksServicePort;
use super::service::SelectMarksService;
use crate::passes::concepts::reachability::interface::ReachabilityServicePort;
use instrumentation::Instruments;

/// Bind the caller's recorder and immediate dependencies.
pub(crate) fn new(
    instruments: impl Instruments,
    analysis: impl ReachabilityServicePort,
) -> impl SelectMarksServicePort {
    SelectMarksService::new(instruments, analysis)
}
