//! Bind the worker's siblings reader.

use super::interface::SiblingsServicePort;

/// Measure name and type classification on this worker.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl SiblingsServicePort + Clone + Send + Sync + 'static {
    super::service::SiblingsService::new(instruments)
}
