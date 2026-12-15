//! Bind the worker's siblings reader.
use super::interface::SiblingsServicePort;
use super::service::SiblingsService;
use ryo_language::Instruments;

/// Measure name and type classification on this worker.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl SiblingsServicePort + Clone + Send + Sync + 'static {
    SiblingsService::new(instruments)
}
