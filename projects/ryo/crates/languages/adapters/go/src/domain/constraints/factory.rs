//! Bind the build directive reader to the chosen worker.
use super::interface::ConstraintsServicePort;

/// Classify and project header comments with the worker recorder.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl crate::domain::go_names::interface::GoNamesServicePort + Send + Sync + 'static,
) -> impl ConstraintsServicePort + Send + Sync + 'static {
    super::service::ConstraintsService::new(instruments, names)
}
