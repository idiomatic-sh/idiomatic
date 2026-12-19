//! Bind the caller's recorder for flow.
use super::interface::FlowServicePort;
use super::service::FlowService;
use instrumentation::Instruments;
/// Create the flow service on the selected worker.
pub fn new(instruments: impl Instruments) -> impl FlowServicePort + Clone {
    FlowService::new(instruments)
}
