//! Bind module note extraction for one Rust worker.
use super::interface::FactExtractionServicePort;
use super::service::FactExtractionService;
use ryo_language::{Decoded, ElementReads, Instruments};

/// Read notes with the worker's element reader and decoder.
pub(crate) fn new(
    instruments: impl Instruments,
    elements: impl ElementReads + Send + Sync,
    decoded: impl Decoded + Send + Sync,
) -> impl FactExtractionServicePort + Send + Sync {
    FactExtractionService::new(elements, decoded, instruments)
}
