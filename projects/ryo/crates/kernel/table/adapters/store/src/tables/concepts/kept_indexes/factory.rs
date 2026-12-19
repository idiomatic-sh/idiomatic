//! Bind kept indexes before opening the worker.
use super::interface::KeptIndexesServicePort;
use super::service::KeptIndexesService;
use instrumentation::Instruments;
use ryo_table::row_lookup::interface::RowLookupServicePort;
use ryo_table::tables::types::WorkerShare;

/// Bind dependencies to build and reuse per-column row indexes.
pub fn new<I, L>(lookup: L, share: WorkerShare, instruments: I) -> impl KeptIndexesServicePort
where
    I: Instruments,
    L: RowLookupServicePort,
{
    KeptIndexesService::new(lookup, share, instruments)
}
