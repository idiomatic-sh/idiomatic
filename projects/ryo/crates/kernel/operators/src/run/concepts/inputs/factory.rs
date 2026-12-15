//! Resolve physical inputs with the selected native reader.
use super::interface::InputsServicePort;
use super::service::InputsService;
use crate::run::concepts::native_tables;
use instrumentation::Instruments;

/// Borrow the observer already installed for this kernel execution.
pub(crate) fn new<I>(instruments: &I) -> impl InputsServicePort + '_
where
    I: Instruments,
{
    InputsService::new(instruments, native_tables::factory::new(instruments))
}
