//! Bind the selected dictionary.
use super::interface::ClauseBindingServicePort;
use super::service::ClauseBindingService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
/// Prepare content clauses with the caller's vocabulary.
pub fn new(
    dictionaries: impl InternServicePort,
    instruments: impl Instruments,
) -> impl ClauseBindingServicePort {
    ClauseBindingService::new(dictionaries, instruments)
}
