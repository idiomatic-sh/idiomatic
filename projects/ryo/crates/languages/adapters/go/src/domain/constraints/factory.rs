//! Bind the build directive reader to the chosen worker.
use super::interface::ConstraintsServicePort;

/// Classify and project header comments with the worker recorder.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl ConstraintsServicePort + Send + Sync + 'static {
    super::service::ConstraintsService::new(instruments)
}
