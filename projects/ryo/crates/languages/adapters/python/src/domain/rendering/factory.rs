//! Bind expression rendering to the selected Python vocabulary.
use super::interface::RenderingServicePort;
use super::service::RenderingService;
use crate::domain::model_names::interface::NameBatchServicePort;
use ryo_language::Instruments;

/// Keep the vocabulary and measurements on the file worker.
pub(crate) fn new<I>(
    spelling: impl NameBatchServicePort,
    instruments: I,
) -> impl RenderingServicePort<Instruments = I> + Send + Sync + 'static
where
    I: Instruments,
{
    RenderingService::new(spelling, instruments)
}
