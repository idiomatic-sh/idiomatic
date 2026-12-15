//! Provide reusable tree workers and source-coordinate cursors.
use crate::{locate::interface::LocateServicePort, tree_read::interface::TreeReadServicePort};
/// Each call creates independent storage with the selected worker instrumentation.
pub trait TreesServicePort: Clone + Send + Sync + 'static {
    /// A tree with both parser and query views.
    type File: TreeReadServicePort;
    /// An independently advancing source cursor.
    type Locate: LocateServicePort;
    /// Allocate an empty tree for a worker.
    fn empty(&self) -> Self::File;
    /// Open an empty coordinate cursor for a worker.
    fn locate(&self) -> Self::Locate;
}
