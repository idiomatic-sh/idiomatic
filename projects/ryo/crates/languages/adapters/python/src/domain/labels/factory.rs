//! Bind the ordered Python field vocabulary to the provider's recorder.
use super::interface::LabelsServicePort;
use super::service::LabelsService;
use ryo_language::Instruments;

/// Select Python's ordered fields once for this worker.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl LabelsServicePort + Clone + Send + Sync + 'static {
    LabelsService::new(instruments)
}
