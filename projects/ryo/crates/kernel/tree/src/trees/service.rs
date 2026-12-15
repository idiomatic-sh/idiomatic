//! Create fresh worker storage with the dependencies selected at composition.
use super::interface::TreesServicePort;
use crate::{
    locate::interface::LocateServicePort,
    tree_read::{interface::TreeReadServicePort, types::FileTreePoint},
};
/// Statically selected constructors shared by cloned workers.
#[derive(Clone)]
pub(super) struct TreesService<I, R, C> {
    /// Worker instrumentation shared with both selected constructors.
    instruments: I,
    /// Create a worker's tree storage.
    read: R,
    /// Create a worker's coordinate index.
    locate: C,
}
impl<I: instrumentation::Instruments, R, C> TreesService<I, R, C> {
    /// Bind the constructor pair once for this worker.
    pub(super) fn new(instruments: I, read: R, locate: C) -> Self {
        Self {
            instruments,
            read,
            locate,
        }
    }
}
impl<I: instrumentation::Instruments, R, C, T, L> TreesServicePort for TreesService<I, R, C>
where
    R: Fn() -> T + Clone + Send + Sync + 'static,
    C: Fn() -> L + Clone + Send + Sync + 'static,
    T: TreeReadServicePort,
    L: LocateServicePort,
{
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
