//! Construct the worker's field placing service.
use super::interface::FieldPlacingServicePort;
use super::service::FieldPlacingService;
use ryo_language::Instruments;

/// Bind the recorder and field classification inputs.
pub(crate) fn new<I>(instruments: I) -> impl FieldPlacingServicePort<Instruments = I>
where
    I: Instruments,
{
    FieldPlacingService::new(instruments)
}
