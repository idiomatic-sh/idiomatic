//! Bind the worker's `constant_numbers` service.
use super::interface::ConstantNumbersServicePort;
use super::service::ConstantNumbersService;
use ryo_language::Instruments;

/// Bind the selected inputs for the lifetime of the reader.
pub(crate) fn new(instruments: impl Instruments) -> impl ConstantNumbersServicePort {
    ConstantNumbersService::new(instruments)
}
