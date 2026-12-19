//! Bind caller-selected dependencies behind the component contract.
use super::interface::RemappingServicePort;
use super::service::RemappingService;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(instruments: impl Instruments) -> impl RemappingServicePort {
    RemappingService::new(instruments)
}
