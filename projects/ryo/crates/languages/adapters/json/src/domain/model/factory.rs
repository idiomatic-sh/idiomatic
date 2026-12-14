//! Bind model resets to the worker's recorder.

/// Retain the same kit for every file.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::ModelServicePort {
    super::service::ModelService::new(instruments)
}
