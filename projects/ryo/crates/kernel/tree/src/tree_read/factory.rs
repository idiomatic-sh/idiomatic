//! Bind tree storage and lookup buffers to one worker.
use super::interface::TreeReadServicePort;
use super::service::TreeReadService;
use crate::numbering::interface::NumberingServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_write::interface::TreeWriteServicePort;
use instrumentation::Instruments;
/// A fresh tree with its own staging and offset index storage.
pub fn new<Q>(
    instruments: impl Instruments,
    numbering: impl NumberingServicePort,
    lookup: Q,
    publication: impl TreeWriteServicePort,
) -> impl TreeReadServicePort<Lookup = Q>
where
    Q: TreeLookupServicePort,
{
    TreeReadService::new(instruments, numbering, lookup, publication)
}
