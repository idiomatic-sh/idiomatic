//! Column pool contract injected into the store factory.

use super::types::PoolColumns;
use ryo_table::{CellWord, Count, RowCount, WorkerShare};

/// The column pool contract injected through `Stores::new` so a pool policy can be swapped.
pub trait ColumnPool: Clone + Send + Sync {
    /// A worker's share guard while held; dropping it restores the share it replaced.
    type Share;

    /// Sets this thread's share of the pool for one worker store; zero workers count as one.
    fn share(&self, share: WorkerShare) -> Self::Share;

    /// Returns a worker-bound pool handle associated with `share`, avoiding shared registry lookups.
    #[must_use = "use the returned worker-bound pool handle for subsequent pool operations"]
    fn for_share(&self, share: &Self::Share) -> Self;

    /// Acquires an empty list of columns with outer room for `columns`.
    fn list(&self, columns: Count) -> PoolColumns;

    /// Appends `columns` cleared vectors with room for `room` rows in one pool borrow.
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns);

    /// Appends `columns` exact-capacity retained vectors with room for `room` rows, accounting
    /// their capacity against this thread's pool budget without stealing idle pooled buffers, and
    /// returns the exact cell count charged into the active pool slot.
    fn take_retained(&self, room: RowCount, columns: Count, into: &mut PoolColumns) -> Count;

    /// Reconciles an existing retained table's budget charge from `previous` to `next` cells
    /// (for example after growth, column installation, or compaction), evicting excess idle pooled
    /// columns outside the lock, and returns the exact newly charged cell count.
    fn recharge_retained(&self, previous: Count, next: Count) -> Count;

    /// Returns a table's columns and outer list back to the pool in one borrow.
    fn give(&self, columns: PoolColumns);

    /// Releases `retained_cells` previously charged by [`Self::take_retained`] or
    /// [`Self::recharge_retained`] and returns eligible columns back to the pool within its active
    /// budget.
    fn give_retained(&self, retained_cells: Count, columns: PoolColumns);
}

/// Batches exchanged by the pool and its consumers.
pub trait ColumnBatch {
    /// Number of reusable columns.
    #[must_use]
    fn width(&self) -> Count;
    /// Take cleared donor buffers, reserving room and allocating missing buffers.
    fn take_from(&mut self, donor: &mut Self, room: RowCount, width: Count);
}

/// Internal access to the vector of buffers during table construction.
pub(crate) trait ColumnBuffers {
    /// Extract the batch without copying column data.
    fn into_vec(self) -> Vec<Vec<CellWord>>;
    /// Install or reuse individual buffers.
    fn as_mut_vec(&mut self) -> &mut Vec<Vec<CellWord>>;
}
