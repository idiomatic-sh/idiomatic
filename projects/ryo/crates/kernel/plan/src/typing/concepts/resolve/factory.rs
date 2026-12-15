//! Construct the component behind its contract.
use super::interface::ResolveServicePort;
use super::service::ResolveService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl ResolveServicePort {
    ResolveService::new(instruments)
}
