//! Construct the component behind its contract.
use super::interface::DemandServicePort;
use super::service::DemandService;
use instrumentation::Instruments;

/// Keep the selected demand recorder for the lifetime of a worker.
pub(crate) fn new<I>(instruments: I) -> impl DemandServicePort
where
    I: Instruments,
{
    DemandService::new(instruments)
}
