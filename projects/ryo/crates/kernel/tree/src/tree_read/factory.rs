//! Bind tree storage and lookup buffers to one worker.
use super::interface::TreeReadServicePort;
use super::service::TreeReadService;
use crate::numbering::interface::NumberingServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_write::interface::TreeWriteServicePort;
use instrumentation::Instruments;
use ryo_table::row_lookup::interface::RowLookupServicePort;
/// A fresh tree with its own staging and offset index storage.
pub(crate) fn new<Q>(
    instruments: impl Instruments,
    indexes: impl RowLookupServicePort + 'static,
    numbering: impl NumberingServicePort,
    lookup: Q,
    publication: impl TreeWriteServicePort,
) -> impl TreeReadServicePort<Lookup = Q>
where
    Q: TreeLookupServicePort,
{
    TreeReadService::new(instruments, indexes, numbering, lookup, publication)
}
