//! Bundle a pair of statically selected worker constructors.
use super::{interface::TreesServicePort, service::TreesService};
use crate::{locate::interface::LocateServicePort, tree_read::interface::TreeReadServicePort};
/// Retain constructor selection until the worker is dropped.
pub(crate) fn new<T, L, Q>(
    instruments: impl instrumentation::Instruments,
    lookup: Q,
    read: impl Fn() -> T + Clone + Send + Sync + 'static,
    locate: impl Fn() -> L + Clone + Send + Sync + 'static,
) -> impl TreesServicePort
where
    T: TreeReadServicePort<Lookup = Q>,
    Q: crate::tree_lookup::interface::TreeLookupServicePort,
    L: LocateServicePort,
{
    TreesService::new(instruments, lookup, read, locate)
}
