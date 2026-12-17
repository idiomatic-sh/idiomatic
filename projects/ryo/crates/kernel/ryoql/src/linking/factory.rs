//! Bind caller-selected dependencies behind the component contract.
use super::interface::LinkingServicePort;
use super::service::LinkingService;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(instruments: impl Instruments) -> impl LinkingServicePort {
    LinkingService::new(instruments)
}
