//! Column pool contract injected into the store factory.

use super::types::PoolColumns;
use ryo_table::{Count, RowCount, WorkerShare};

/// The column pool contract injected through `Stores::new` so a pool policy can be swapped.
pub trait ColumnPool: Clone + Send + Sync {
    /// A worker's share guard while held; dropping it restores the share it replaced.
    type Share;

    /// Sets this thread's share of the pool for one worker store; zero workers count as one.
    fn share(&self, share: WorkerShare) -> Self::Share;

    /// Returns a worker-bound pool handle associated with `share`, avoiding shared registry lookups.
    #[must_use = "use the returned worker-bound pool handle for subsequent pool operations"]
    fn for_share(&self, _share: &Self::Share) -> Self {
        self.clone()
    }

    /// Acquires an empty list of columns with outer room for `columns`.
    fn list(&self, columns: Count) -> PoolColumns;

    /// Appends `columns` cleared vectors with room for `room` rows in one pool borrow.
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns);

    /// Returns a table's columns and outer list back to the pool in one borrow.
    fn give(&self, columns: PoolColumns);
}
