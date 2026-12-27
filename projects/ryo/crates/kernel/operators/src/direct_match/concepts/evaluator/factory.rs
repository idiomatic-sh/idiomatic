//! Factory for the measured surviving-candidate evaluator.

use super::interface::EvaluatorServicePort;
use super::service::EvaluatorService;
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use instrumentation::Instruments;

/// Construct a measured `EvaluatorServicePort` bound to `reachability` and `instruments`.
pub fn new<G, I>(reachability: G, instruments: I) -> impl EvaluatorServicePort
where
    G: FlowReachabilityServicePort,
    I: Instruments,
{
    EvaluatorService::new(reachability, instruments)
}
