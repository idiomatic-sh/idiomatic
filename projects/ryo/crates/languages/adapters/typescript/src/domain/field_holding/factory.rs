//! Construct the worker's field holding service.

use super::interface::FieldHoldingServicePort;
use crate::domain::field_placing::interface::FieldPlacingServicePort;

/// Bind the recorder and field classification inputs.
pub(crate) fn new<I>(
    instruments: I,
    placing: impl FieldPlacingServicePort<Instruments = I>,
) -> impl FieldHoldingServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::FieldHoldingService::new(instruments, placing)
}
