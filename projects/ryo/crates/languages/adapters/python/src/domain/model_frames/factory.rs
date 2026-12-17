//! Bind the worker's frames pass.
use super::interface::ModelFramesServicePort;
use super::service::ModelFramesService;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(instruments: I) -> impl ModelFramesServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    ModelFramesService::new(instruments)
}
