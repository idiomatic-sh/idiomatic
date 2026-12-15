//! Bind kept indexes before opening the worker.
use super::interface::KeptIndexesServicePort;
use super::service::KeptIndexesService;
use instrumentation::Instruments;
use ryo_table::row_lookup::interface::RowLookupServicePort;
use std::cell::RefCell;
/// Bind dependencies to build and reuse per-column row indexes.
pub(crate) fn new<I, L>(lookup: RefCell<L>, instruments: I) -> impl KeptIndexesServicePort
where
    I: Instruments,
    L: RowLookupServicePort,
{
    KeptIndexesService::new(lookup, instruments)
}
