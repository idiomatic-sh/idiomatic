//! Construct the component behind its contract.
use super::interface::TableServicePort;
use super::service::TableService;
use crate::row_key::interface::RowKeyServicePort;
use crate::row_lookup::interface::RowLookupServicePort;
/// Bind the worker's inputs once.
pub(crate) fn new(
    instruments: impl instrumentation::Instruments,
    keys: impl RowKeyServicePort,
    lookup: impl RowLookupServicePort,
) -> impl TableServicePort {
    TableService::new(instruments, keys, lookup)
}
