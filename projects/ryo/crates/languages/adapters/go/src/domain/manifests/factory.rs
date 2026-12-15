//! Select the manifest demand classifier at project composition.
use super::interface::ManifestsServicePort;
use super::service::ManifestsService;
use ryo_language::Instruments;

/// Measure demand with the project recorder.
pub(crate) fn new(instruments: impl Instruments) -> impl ManifestsServicePort + Send + Sync {
    ManifestsService::new(instruments)
}
