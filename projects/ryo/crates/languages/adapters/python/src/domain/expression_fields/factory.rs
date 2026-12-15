//! Construct the Python expression field writer.

/// Keep one expression projection on the parser worker.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::ExpressionFieldsServicePort + Send + Sync + 'static {
    super::service::ExpressionFieldsService::new(instruments)
}
