//! Bind caller-selected dependencies behind the component contract.
use super::interface::ProgramServicePort;
use super::service::ProgramService;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(instruments: impl Instruments) -> impl ProgramServicePort {
    ProgramService::new(instruments)
}
