//! Construct the component behind its contract.
use super::interface::AxisMarksServicePort;
use super::service::AxisMarksService;
use crate::passes::concepts::expressions::interface::ExpressionsServicePort;
use crate::passes::concepts::reachability::interface::ReachabilityServicePort;
use instrumentation::Instruments;

/// Bind the caller's recorder and immediate dependencies.
pub(crate) fn new(
    instruments: impl Instruments,
    expressions: impl ExpressionsServicePort,
    analysis: impl ReachabilityServicePort,
) -> impl AxisMarksServicePort {
    AxisMarksService::new(instruments, expressions, analysis)
}
