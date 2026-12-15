//! Bind the ordered Python field vocabulary to the provider's recorder.

/// Select Python's ordered fields once for this worker.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::LabelsServicePort + Clone + Send + Sync + 'static {
    super::service::LabelsService::new(instruments)
}
