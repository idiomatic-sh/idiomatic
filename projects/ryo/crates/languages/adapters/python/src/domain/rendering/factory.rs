//! Bind expression rendering to the selected Python vocabulary.
use super::interface::RenderingServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
/// Keep the vocabulary and measurements on the file worker.
pub(crate) fn new<I>(
    spelling: impl NameBatchServicePort,
    instruments: I,
) -> impl RenderingServicePort<Instruments = I> + Send + Sync + 'static
where
    I: ryo_language::Instruments,
{
    super::service::RenderingService::new(spelling, instruments)
}
