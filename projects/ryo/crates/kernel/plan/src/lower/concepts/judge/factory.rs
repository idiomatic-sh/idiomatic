//! Judge operations for the selected lowering graph.
use super::interface::JudgeServicePort;
use super::service::JudgeService;
use instrumentation::Instruments;

/// Bind the recorder and selected collaborators.
pub fn new(instruments: impl Instruments) -> impl JudgeServicePort {
    JudgeService::new(instruments)
}
