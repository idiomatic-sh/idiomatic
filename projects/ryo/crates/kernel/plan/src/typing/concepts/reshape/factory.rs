//! Construct the component behind its contract.
use super::interface::ReshapeServicePort;
use super::service::ReshapeService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl ReshapeServicePort {
    ReshapeService::new(instruments)
}
