//! Bind caller-selected dependencies behind the component contract.
use super::interface::InputsServicePort;
use super::service::InputsService;
use crate::run::concepts::native_tables::interface::NativeTablesServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Retain the observer selected at worker construction.
pub fn new<I>(
    instruments: I,
    tables: impl NativeTablesServicePort + Send + Sync + Clone,
    writers: impl WritersServicePort + Clone + Send + Sync,
) -> impl InputsServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    InputsService::new(instruments, tables, writers)
}
