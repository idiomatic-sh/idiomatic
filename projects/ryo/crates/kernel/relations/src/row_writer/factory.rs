//! Bind partial report delivery to the worker's recorder.
use super::interface::RowWriterServicePort;
use super::service::RowWriterService;
use instrumentation::Instruments;

/// Record delivery on the selected worker.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl RowWriterServicePort + Clone + Send + Sync {
    RowWriterService::new(instruments)
}
