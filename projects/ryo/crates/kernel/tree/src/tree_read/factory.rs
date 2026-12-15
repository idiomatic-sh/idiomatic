//! Bind tree storage and lookup buffers to one worker.
use super::{interface::TreeReadServicePort, service::TreeReadService};
use ryo_table::row_lookup::interface::RowLookupServicePort;
/// A fresh tree with its own staging and offset index storage.
pub(crate) fn new<Q: crate::tree_lookup::interface::TreeLookupServicePort>(
    indexes: impl RowLookupServicePort + 'static,
    numbering: impl crate::numbering::interface::NumberingServicePort,
    lookup: Q,
    publication: impl crate::tree_write::interface::TreeWriteServicePort,
) -> impl TreeReadServicePort<Lookup = Q> {
    TreeReadService::new(indexes, numbering, lookup, publication)
}
