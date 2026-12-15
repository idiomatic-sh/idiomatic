//! Read and measure the worker’s native relation projections.
use super::interface::NativeTablesServicePort;
use super::service::NativeTablesService;
use instrumentation::Instruments;

/// Borrow the observer already installed for this kernel execution.
pub(crate) fn new<I: Instruments>(instruments: &I) -> impl NativeTablesServicePort + '_ {
    NativeTablesService::new(instruments)
}
