//! Construct the component behind its contract.
use super::interface::RootsServicePort;

/// Bind the supplied collaborators to the screening scope.
pub(crate) fn new<I>(instruments: I) -> impl RootsServicePort
where
    I: instrumentation::Instruments,
{
    super::service::RootsService::new(instruments)
}
