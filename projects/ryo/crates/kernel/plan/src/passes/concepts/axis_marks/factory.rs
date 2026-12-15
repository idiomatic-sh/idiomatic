//! Construct the component behind its contract.
use super::interface::AxisMarksServicePort;
use super::service::AxisMarksService;
use crate::passes::concepts::plan_expressions::interface::PlanExpressionsServicePort;
use crate::passes::concepts::reachability::interface::ReachabilityServicePort;
use instrumentation::Instruments;

/// Bind the caller's recorder and immediate dependencies.
pub(crate) fn new(
    instruments: impl Instruments,
    expressions: impl PlanExpressionsServicePort,
    analysis: impl ReachabilityServicePort,
) -> impl AxisMarksServicePort {
    AxisMarksService::new(instruments, expressions, analysis)
}
