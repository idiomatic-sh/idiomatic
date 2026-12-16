//! Bind the worker's prefix match operations.
use super::interface::PrefixMatchServicePort;
use super::service::PrefixMatchService;
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Keep the supplied components for this worker.
pub fn new<I, T>(
    instruments: I,
    reader: T,
) -> impl PrefixMatchServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    T: TreeLookupServicePort,
{
    PrefixMatchService::new(instruments, reader)
}
