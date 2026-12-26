//! Select a recorder for graph evaluation.
use super::interface::FlowReachabilityServicePort;
use super::service::FlowReachabilityService;
use instrumentation::Instruments;
/// Construct the path evaluator.
pub fn new(instruments: impl Instruments) -> impl FlowReachabilityServicePort {
    FlowReachabilityService::new(instruments)
}
