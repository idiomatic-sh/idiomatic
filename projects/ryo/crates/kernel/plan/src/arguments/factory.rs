//! Construct the component behind its contract.
use super::interface::ArgumentsServicePort;
use super::service::ArgumentsService;
use crate::deduplication::interface::DeduplicationServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl ArgumentsServicePort + DeduplicationServicePort + Clone {
    ArgumentsService::new(instruments)
}
