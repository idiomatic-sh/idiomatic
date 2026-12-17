//! Bind caller-selected dependencies behind the component contract.
use super::interface::ExpandingServicePort;
use super::service::ExpandingService;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(instruments: impl Instruments) -> impl ExpandingServicePort {
    ExpandingService::new(instruments)
}
