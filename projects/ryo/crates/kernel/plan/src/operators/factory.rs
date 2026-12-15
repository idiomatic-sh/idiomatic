//! Construct the component behind its contract.
use super::interface::OperatorsServicePort;
use super::service::OperatorsService;
use crate::arguments::interface::ArgumentsServicePort;
use crate::parsers::interface::ParsersServicePort;
use crate::text_ops::interface::TextOpsServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    arguments: impl ArgumentsServicePort,
    parsers: impl ParsersServicePort,
    text: impl TextOpsServicePort,
    instruments: impl Instruments,
) -> impl OperatorsServicePort {
    OperatorsService::new(arguments, parsers, text, instruments)
}
