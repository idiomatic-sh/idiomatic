//! Bind the candidate planner to the worker's instruments.
use super::interface::SelectExecutionServicePort;
use super::service::SelectExecutionService;
use instrumentation::Instruments;

/// Choose candidate sources with the worker's recorder.
pub fn new(kit: impl Instruments) -> impl SelectExecutionServicePort {
    SelectExecutionService::new(kit)
}
