//! Bundle a pair of statically selected worker constructors.
use super::interface::TreesServicePort;
use crate::{locate::interface::LocateServicePort, tree_read::interface::TreeReadServicePort};
/// Retain constructor selection until the worker is dropped.
pub(crate) fn new<T, L>(
    read: impl Fn() -> T + Clone + Send + Sync + 'static,
    locate: impl Fn() -> L + Clone + Send + Sync + 'static,
) -> impl TreesServicePort
where
    T: TreeReadServicePort,
    L: LocateServicePort,
{
    TreesService { read, locate }
}
/// Statically selected constructors shared by cloned workers.
#[derive(Clone)]
struct TreesService<R, C> {
    /// Create a worker's tree storage.
    read: R,
    /// Create a worker's coordinate index.
    locate: C,
}
impl<R, C, T, L> TreesServicePort for TreesService<R, C>
where
    R: Fn() -> T + Clone + Send + Sync + 'static,
    C: Fn() -> L + Clone + Send + Sync + 'static,
    T: TreeReadServicePort,
    L: LocateServicePort,
{
    type File = T;
    type Locate = L;
    fn empty(&self) -> T {
        (self.read)()
    }
    fn locate(&self) -> L {
        (self.locate)()
    }
}
