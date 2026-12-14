//! Construct the worker's numbered fields service.

use super::interface::NumberedFieldsServicePort;
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::field_placing::interface::FieldPlacingServicePort;

/// Bind the recorder and field classification inputs.
pub(crate) fn new<I>(
    instruments: I,
    placing: impl FieldPlacingServicePort<Instruments = I>,
    holding: impl FieldHoldingServicePort<Instruments = I>,
) -> impl NumberedFieldsServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::NumberedFieldsService::new(instruments, placing, holding)
}
