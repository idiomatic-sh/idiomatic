//! Bind caller-selected dependencies behind the component contract.
use super::interface::FragmentBindingServicePort;
use super::service::FragmentBindingService;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(instruments: impl Instruments) -> impl FragmentBindingServicePort {
    FragmentBindingService::new(instruments)
}
