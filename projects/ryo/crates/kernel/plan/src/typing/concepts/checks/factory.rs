//! Construct the component behind its contract.
use super::interface::ChecksServicePort;
use super::service::ChecksService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl ChecksServicePort {
    ChecksService::new(instruments)
}
