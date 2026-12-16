//! Read and measure the worker’s native relation projections.
use super::interface::NativeTablesServicePort;
use super::service::NativeTablesService;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Retain the observer selected at worker construction.
pub fn new<I>(
    instruments: I,
    writers: impl WritersServicePort + Clone + Send + Sync,
) -> impl NativeTablesServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    NativeTablesService::new(instruments, writers)
}
