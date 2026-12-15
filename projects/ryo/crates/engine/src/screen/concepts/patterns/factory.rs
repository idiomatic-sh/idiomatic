//! Construct the component behind its contract.
use super::interface::PatternsServicePort;
use super::service::PatternsService;
use instrumentation::Instruments;
use ryo_operators::CompareServicePort;

/// Bind the supplied collaborators to the screening scope.
pub(crate) fn new<C, I>(compare: C, instruments: I) -> impl PatternsServicePort
where
    C: CompareServicePort + Send + Sync,
    I: Instruments,
{
    PatternsService::new(compare, instruments)
}
