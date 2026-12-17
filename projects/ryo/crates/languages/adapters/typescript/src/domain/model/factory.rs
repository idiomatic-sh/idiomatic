//! Construct the worker's index manager.
use super::interface::ModelServicePort;
use super::service::ModelService;
use ryo_language::Instruments;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;

/// Bind the recorder and the selected structural key implementation.
pub(crate) fn new<I>(
    instruments: I,
    keys: impl Keys + Clone + Send + Sync + 'static,
) -> impl ModelServicePort<Instruments = I>
where
    I: Instruments,
{
    ModelService::new(instruments, keys)
}
