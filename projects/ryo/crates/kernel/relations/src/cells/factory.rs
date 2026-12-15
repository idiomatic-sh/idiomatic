//! Bind row encoding to the worker's recorder.
use super::interface::CellsServicePort;
use super::service::CellsService;
use instrumentation::Instruments;

/// Borrow the caller's recorder for this encoder.
pub(crate) fn new(instruments: &impl Instruments) -> impl CellsServicePort {
    CellsService::new(instruments)
}
