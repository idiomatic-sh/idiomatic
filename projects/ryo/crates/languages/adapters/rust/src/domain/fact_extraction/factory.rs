//! Bind module note extraction for one Rust worker.
use super::interface::FactExtractionServicePort;
use super::service::FactExtractionService;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use ryo_language::Instruments;

/// Read notes with the worker's element reader and decoder.
pub(crate) fn new(
    instruments: impl Instruments,
    elements: impl Columns + Send + Sync,
) -> impl FactExtractionServicePort + Send + Sync {
    FactExtractionService::new(elements, instruments)
}
