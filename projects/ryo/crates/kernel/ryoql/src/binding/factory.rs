//! Bind caller-selected dependencies behind the component contract.
use super::interface::BindingServicePort;
use super::service::BindingService;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(instruments: impl Instruments) -> impl BindingServicePort {
    BindingService::new(instruments)
}
