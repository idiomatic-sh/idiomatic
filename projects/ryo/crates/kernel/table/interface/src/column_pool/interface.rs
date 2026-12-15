//! The `column_pool` contract.

use crate::table::types::Count;
use crate::table::types::RowCount;
use crate::tables::types::WorkerShare;
/// Budgeted column storage shared by a worker group.
pub trait ColumnPoolServicePort: Clone + Send + Sync {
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

use super::types::PoolColumns;
