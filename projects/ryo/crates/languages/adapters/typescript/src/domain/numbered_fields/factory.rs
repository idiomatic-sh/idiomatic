//! Construct the worker's numbered fields service.
use super::interface::NumberedFieldsServicePort;
use super::service::NumberedFieldsService;
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::field_placing::interface::FieldPlacingServicePort;
use ryo_language::Instruments;

/// Bind the recorder and field classification inputs.
pub(crate) fn new<I>(
    instruments: I,
    placing: impl FieldPlacingServicePort<Instruments = I>,
    holding: impl FieldHoldingServicePort<Instruments = I>,
) -> impl NumberedFieldsServicePort<Instruments = I>
where
    I: Instruments,
{
    NumberedFieldsService::new(instruments, placing, holding)
}
