//! Bind the worker's prefix match operations.
use super::interface::PrefixMatchServicePort;

/// Keep the supplied components for this worker.
pub(crate) fn new<I, T>(
    instruments: I,
    reader: T,
) -> impl PrefixMatchServicePort + Clone + Send + Sync
where
    I: instrumentation::Instruments,
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    super::service::PrefixMatchService::new(instruments, reader)
}
