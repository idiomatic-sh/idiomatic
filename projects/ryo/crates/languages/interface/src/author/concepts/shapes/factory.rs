//! Bind the worker's recorder to lazy shape preparation.
use super::interface::ShapesServicePort;
use super::service::ShapePreparationService;
use instrumentation::Instruments;

/// Retain one recorder across cold and cached reads.
pub(crate) fn new(instruments: impl Instruments) -> impl ShapesServicePort + Send + Sync + 'static {
    ShapePreparationService::new(instruments)
}
