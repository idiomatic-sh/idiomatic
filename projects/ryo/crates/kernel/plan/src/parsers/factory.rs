//! Construct the component behind its contract.
use super::interface::ParsersServicePort;
use super::service::ParsersService;
use crate::arguments::interface::ArgumentsServicePort;
use crate::captures::interface::CapturesServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    arguments: impl ArgumentsServicePort + Clone,
    instruments: impl Instruments,
) -> impl ParsersServicePort + CapturesServicePort + Clone {
    ParsersService::new(arguments, instruments)
}
