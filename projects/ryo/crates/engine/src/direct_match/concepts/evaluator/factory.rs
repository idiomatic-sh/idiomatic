//! Factory for the surviving-candidate evaluator.

use super::interface::EvaluatorServicePort;
use super::service::EvaluatorService;
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use instrumentation::Instruments;

/// Construct a measured `EvaluatorServicePort`.
pub(crate) fn new<I, G>(instruments: I, reachability: G) -> impl EvaluatorServicePort
where
    I: Instruments,
    G: FlowReachabilityServicePort + Send + Sync,
{
    EvaluatorService::new(instruments, reachability)
}
