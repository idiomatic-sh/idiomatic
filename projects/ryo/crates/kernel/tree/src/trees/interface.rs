//! Provide reusable tree workers and source-coordinate cursors.
use crate::locate::interface::LocateServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_read::interface::TreeReadServicePort;
/// Each call creates independent storage with the selected worker instrumentation.
pub trait TreesServicePort: Clone + Send + Sync + 'static {
    /// File-independent reader with this worker’s configuration.
    type Lookup: TreeLookupServicePort;
    /// Lend queries for a file supplied by another worker.
    fn lookup(&self) -> &Self::Lookup;
    /// A tree with both parser and query views.
    type File: TreeReadServicePort<Lookup = Self::Lookup>;
    /// An independently advancing source cursor.
    type Locate: LocateServicePort;
    /// Allocate an empty tree for a worker.
    fn empty(&self) -> Self::File;
    /// Open an empty coordinate cursor for a worker.
    fn locate(&self) -> Self::Locate;
}
