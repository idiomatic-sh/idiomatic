//! Bind caller-selected dependencies behind the component contract.
use super::interface::KindConditionsServicePort;
use super::service::KindConditionsService;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(instruments: impl Instruments) -> impl KindConditionsServicePort {
    KindConditionsService::new(instruments)
}
