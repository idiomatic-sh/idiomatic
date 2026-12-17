//! Bind caller-selected dependencies behind the component contract.
use super::interface::ExpandingServicePort;
use super::service::ExpandingService;
use crate::checking::interface::CheckingServicePort;
use crate::rooting::interface::RootingServicePort;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    rooting: impl RootingServicePort,
    checking: impl CheckingServicePort,
    instruments: impl Instruments,
) -> impl ExpandingServicePort {
    ExpandingService::new(rooting, checking, instruments)
}
