//! Bundle a pair of statically selected worker constructors.
use super::{interface::TreesServicePort, service::TreesService};
use crate::{locate::interface::LocateServicePort, tree_read::interface::TreeReadServicePort};
/// Retain constructor selection until the worker is dropped.
pub(crate) fn new<T, L>(
    instruments: impl instrumentation::Instruments,
    read: impl Fn() -> T + Clone + Send + Sync + 'static,
    locate: impl Fn() -> L + Clone + Send + Sync + 'static,
) -> impl TreesServicePort
where
    T: TreeReadServicePort,
    L: LocateServicePort,
{
    TreesService::new(instruments, read, locate)
}
