//! Select the decoder for all Go literal spellings in this worker.
use super::interface::LiteralsServicePort;
/// Bind the streaming decoder to the worker recorder.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl LiteralsServicePort + Clone + Send + Sync + 'static {
    super::service::LiteralsService::new(instruments)
}
