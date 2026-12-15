//! Construct the component behind its contract.
use super::interface::TextOpsServicePort;
use super::service::TextOpsService;
use crate::arguments::interface::ArgumentsServicePort;
use crate::captures::interface::CapturesServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    arguments: impl ArgumentsServicePort + Clone,
    parsers: impl CapturesServicePort + Clone,
    instruments: impl Instruments,
) -> impl TextOpsServicePort + Clone {
    TextOpsService::new(arguments, parsers, instruments)
}
