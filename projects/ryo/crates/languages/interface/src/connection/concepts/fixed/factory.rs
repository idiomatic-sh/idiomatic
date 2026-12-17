//! Bind the recorder for vocabulary lookups.
use super::interface::FixedServicePort;
use super::service::FixedService;
use instrumentation::Instruments;
/// Construct the lookup service.
pub fn new<I: Instruments>(instruments: I) -> impl FixedServicePort {
    FixedService::new(instruments)
}
