//! Construct the Python expression field writer.
use super::interface::ExpressionFieldsServicePort;
use super::service::ExpressionFieldsService;
use ryo_language::Instruments;

/// Keep one expression projection on the parser worker.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl ExpressionFieldsServicePort + Clone + Send + Sync + 'static {
    ExpressionFieldsService::new(instruments)
}
