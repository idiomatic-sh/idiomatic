//! Bind the caller-selected dictionary and recorder.
use super::interface::WordProjectionServicePort;
use super::service::WordProjectionService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Expose the per-file grouping and field-word projection service.
pub fn new(
    dictionaries: impl InternServicePort,
    instruments: impl Instruments,
) -> impl WordProjectionServicePort {
    WordProjectionService::new(dictionaries, instruments)
}
