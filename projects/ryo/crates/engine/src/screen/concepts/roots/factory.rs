//! Construct the component behind its contract.
use super::interface::RootsServicePort;
use super::service::RootsService;
use instrumentation::Instruments;

/// Bind the supplied collaborators to the screening scope.
pub(crate) fn new<I>(instruments: I) -> impl RootsServicePort
where
    I: Instruments,
{
    RootsService::new(instruments)
}
