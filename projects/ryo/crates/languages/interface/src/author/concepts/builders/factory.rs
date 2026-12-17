//! Construct the builders service with worker dependencies.
use super::interface::BuildersServicePort;
use super::service::BuildersService;
use crate::author::concepts::element_reads::interface::ElementReadsServicePort;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use instrumentation::Instruments;

/// Retain the supplied dependencies for this worker.
pub fn new<I, R, S>(instruments: I, reads: R, table: S) -> impl BuildersServicePort
where
    I: Instruments,
    R: ElementReadsServicePort,
    S: SymbolTableServicePort,
{
    BuildersService::new(instruments, reads, table)
}
