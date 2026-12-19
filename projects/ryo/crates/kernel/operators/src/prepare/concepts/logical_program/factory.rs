//! Choose the observer for graph assembly and capture.
use super::interface::LogicalProgramServicePort;
use super::service::LogicalProgramService;
use instrumentation::Instruments;

/// Create the builder used to register, capture and restore plan inputs.
pub fn new(instruments: impl Instruments) -> impl LogicalProgramServicePort {
    LogicalProgramService::new(instruments)
}
