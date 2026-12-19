//! Bundle a pair of statically selected worker constructors.
use crate::locate::interface::LocateServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_read::interface::TreeReadServicePort;
use crate::trees::interface::TreesServicePort;
use instrumentation::Instruments;
/// Forward the selected file queries, tree constructor and cursor constructor unchanged.
pub fn new<T, L, Q>(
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
    crate::trees::factory::new(instruments, lookup, read, locate)
}
