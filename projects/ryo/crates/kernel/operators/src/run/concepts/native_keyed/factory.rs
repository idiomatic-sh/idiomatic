//! Probe the selected native index and record its result.
use super::interface::NativeKeyedServicePort;
use super::service::NativeKeyedService;
use crate::run::concepts::native_tables::interface::NativeTablesServicePort;
use instrumentation::Instruments;

/// Retain the observer selected at worker construction.
pub fn new<I, T>(
    instruments: I,
    tables: T,
) -> impl NativeKeyedServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    T: NativeTablesServicePort + Clone + Send + Sync,
{
    NativeKeyedService::new(instruments, tables)
}
