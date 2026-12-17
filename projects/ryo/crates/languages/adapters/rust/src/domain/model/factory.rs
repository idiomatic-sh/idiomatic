//! Select the index reader for one worker.
use super::interface::ModelServicePort;
use super::service::ModelService;
use ryo_language::Instruments;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort as Shapes;
/// Share the reset operation with the line reader.
pub(crate) fn new(
    instruments: impl Instruments,
    shapes: impl Shapes + Clone + Send + Sync + 'static,
) -> impl ModelServicePort + Clone + Send + Sync + 'static {
    ModelService::new(instruments, shapes)
}
