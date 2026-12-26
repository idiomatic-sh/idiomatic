//! Factory for the measured surviving-candidate evaluator.

use super::interface::EvaluatorServicePort;
use super::service::EvaluatorService;
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;

/// Construct a measured `EvaluatorServicePort` bound to `policy`, `reachability`, and `instruments`.
pub fn new<'a, Pol, G, I>(
    policy: &'a Pol,
    reachability: G,
    instruments: I,
) -> impl EvaluatorServicePort + 'a
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort + 'a,
    I: Instruments + 'a,
{
    EvaluatorService::new(policy, reachability, instruments)
}
