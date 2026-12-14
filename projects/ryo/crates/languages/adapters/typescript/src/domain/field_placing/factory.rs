//! Construct the worker's field placing service.

use super::interface::FieldPlacingServicePort;

/// Bind the recorder and field classification inputs.
pub(crate) fn new<I>(instruments: I) -> impl FieldPlacingServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::FieldPlacingService::new(instruments)
}
