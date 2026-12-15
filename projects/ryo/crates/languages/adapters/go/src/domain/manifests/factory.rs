//! Select the manifest demand classifier at project composition.
use super::interface::ManifestsServicePort;
/// Measure demand with the project recorder.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl ManifestsServicePort + Send + Sync {
    super::service::ManifestsService::new(instruments)
}
