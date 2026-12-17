//! Bind the caller-selected dictionary and recorder.
use super::interface::{FieldWordsServicePort, FileEntryGrouperServicePort};
use super::service::WordProjectionService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Expose the two independently consumable projection roles.
pub fn new(
    dictionaries: impl InternServicePort,
    instruments: impl Instruments,
) -> impl FieldWordsServicePort + FileEntryGrouperServicePort {
    WordProjectionService::new(dictionaries, instruments)
}
