//! Bundle a pair of statically selected worker constructors.
use super::interface::TreesServicePort;
use super::service::TreesService;
use crate::locate::interface::LocateServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_read::interface::TreeReadServicePort;
use instrumentation::Instruments;
/// Retain constructor selection until the worker is dropped.
pub(crate) fn new<T, L, Q>(
    instruments: impl Instruments,
    lookup: Q,
    read: impl Fn() -> T + Clone + Send + Sync + 'static,
    locate: impl Fn() -> L + Clone + Send + Sync + 'static,
) -> impl TreesServicePort
where
    T: TreeReadServicePort<Lookup = Q>,
    Q: TreeLookupServicePort,
    L: LocateServicePort,
{
    TreesService::new(instruments, lookup, read, locate)
}
