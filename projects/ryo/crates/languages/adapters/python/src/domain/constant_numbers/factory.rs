//! Bind the worker's `constant_numbers` service.

use super::interface::ConstantNumbersServicePort;

/// Bind the selected inputs for the lifetime of the reader.
pub(crate) fn new(instruments: impl ryo_language::Instruments) -> impl ConstantNumbersServicePort {
    super::service::ConstantNumbersService::new(instruments)
}
