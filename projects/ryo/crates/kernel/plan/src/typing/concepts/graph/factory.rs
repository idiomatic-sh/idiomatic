//! Construct the component behind its contract.
use super::interface::GraphServicePort;
use super::service::GraphService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl GraphServicePort {
    GraphService::new(instruments)
}
