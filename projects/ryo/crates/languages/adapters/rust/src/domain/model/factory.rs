//! Select the index reader for one worker.
/// Share the reset operation with the line reader.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    shapes: impl ryo_language::Shapes + Clone + Send + Sync + 'static,
) -> impl super::interface::ModelServicePort + Clone + Send + Sync + 'static {
    super::service::ModelService::new(instruments, shapes)
}
