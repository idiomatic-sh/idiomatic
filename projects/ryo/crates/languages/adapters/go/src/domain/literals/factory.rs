//! Select the decoder for all Go literal spellings in this worker.
use super::interface::LiteralsServicePort;
use super::service::LiteralsService;
use ryo_language::Instruments;

/// Bind the streaming decoder to the worker recorder.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl LiteralsServicePort + Clone + Send + Sync + 'static {
    LiteralsService::new(instruments)
}
