//! Construct the component behind its contract.
use super::interface::GroupingServicePort;
use super::service::GroupingService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl GroupingServicePort {
    GroupingService::new(instruments)
}
