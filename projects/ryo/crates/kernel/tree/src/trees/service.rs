//! Create fresh worker storage with the dependencies selected at composition.
use super::interface::TreesServicePort;
use crate::locate::interface::LocateServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_read::interface::TreeReadServicePort;
use crate::tree_read::types::FileTreePoint;
use instrumentation::Instruments;
/// Statically selected constructors shared by cloned workers.
#[derive(Clone)]
pub(super) struct TreesService<I, R, C, Q> {
    /// Worker instrumentation shared with both selected constructors.
    instruments: I,
    /// Shared grammar, text and index lookup.
    lookup: Q,
    /// Create a worker's tree storage.
    read: R,
    /// Create a worker's coordinate index.
    locate: C,
}
impl<I: Instruments, R, C, Q> TreesService<I, R, C, Q> {
    /// Bind the constructor pair once for this worker.
    pub(super) fn new(instruments: I, lookup: Q, read: R, locate: C) -> Self {
        Self {
            instruments,
            lookup,
            read,
            locate,
        }
    }
}
impl<I: Instruments, R, C, T, L, Q> TreesServicePort for TreesService<I, R, C, Q>
where
    R: Fn() -> T + Clone + Send + Sync + 'static,
    C: Fn() -> L + Clone + Send + Sync + 'static,
    T: TreeReadServicePort<Lookup = Q>,
    Q: TreeLookupServicePort,
    L: LocateServicePort,
{
    type Lookup = Q;
    fn lookup(&self) -> &Self::Lookup {
        &self.lookup
    }
    type File = T;
    type Locate = L;
    fn empty(&self) -> Self::File {
        self.instruments
            .measure(FileTreePoint::Empty.into(), &self.read)
    }
    fn locate(&self) -> Self::Locate {
        (self.locate)()
    }
}
