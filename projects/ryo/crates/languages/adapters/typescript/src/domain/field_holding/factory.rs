//! Construct the worker's field holding service.
use super::interface::FieldHoldingServicePort;
use super::service::FieldHoldingService;
use crate::domain::field_placing::interface::FieldPlacingServicePort;
use ryo_language::Instruments;

/// Bind the recorder and field classification inputs.
pub(crate) fn new<I>(
    instruments: I,
    placing: impl FieldPlacingServicePort<Instruments = I>,
) -> impl FieldHoldingServicePort<Instruments = I>
where
    I: Instruments,
{
    FieldHoldingService::new(instruments, placing)
}
