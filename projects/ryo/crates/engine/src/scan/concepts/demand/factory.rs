//! Construct the component behind its contract.
use super::{interface::DemandServicePort, service::DemandService};
/// Keep the selected demand recorder for the lifetime of a worker.
pub(crate) fn new<I>(instruments: I) -> impl DemandServicePort
where
    I: instrumentation::Instruments,
{
    DemandService::new(instruments)
}
