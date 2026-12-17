//! Bind the recorder for vocabulary lookups.
use super::interface::FixedServicePort;
use super::service::FixedService;
use instrumentation::Instruments;
/// Construct the lookup service.
pub fn new<I>(instruments: I) -> impl FixedServicePort
where
    I: Instruments,
{
    FixedService::new(instruments)
}
