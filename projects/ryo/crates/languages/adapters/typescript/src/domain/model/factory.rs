//! Construct the worker's index manager.

use super::interface::ModelServicePort;

/// Bind the recorder and the selected structural key implementation.
pub(crate) fn new<I>(
    instruments: I,
    keys: impl ryo_language::Keys + Clone + Send + Sync + 'static,
) -> impl ModelServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::ModelService::new(instruments, keys)
}
