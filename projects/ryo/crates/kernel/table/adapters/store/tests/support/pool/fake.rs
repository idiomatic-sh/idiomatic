//! Counting `ColumnPool` fake verifying batching, drop returns, and share restoration.

use ryo_store::column_pool::interface::ColumnBatch as _;
use ryo_store::column_pool::interface::ColumnPool;
use ryo_store::column_pool::types::PoolColumns;
use ryo_table::{Count, RowCount, WorkerShare};
use std::sync::{Arc, Mutex};

/// Snapshot of call counts recorded by `CountingPool`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PoolCalls {
    /// Number of `share` calls.
    pub shares: usize,
    /// Number of share guard drops (`restore`).
    pub restores: usize,
    /// Number of `list` calls.
    pub lists: usize,
    /// Number of `take` calls.
    pub takes: usize,
    /// Total columns requested across all `take` calls.
    pub taken_columns: usize,
    /// Number of `give` calls.
    pub gives: usize,
}

/// Shared state kept by `CountingPool` clones.
#[derive(Default)]
struct PoolBook {
    /// Pooled columns recycled via `PoolColumns::take_from`.
    columns: PoolColumns,
    /// Aggregate call counters.
    calls: PoolCalls,
}

/// External `ColumnPool` implementation backed solely by `ryo_store`'s public `PoolColumns` API.
#[derive(Clone, Default)]
pub(crate) struct CountingPool {
    /// Shared pool book across factory and worker clones.
    book: Arc<Mutex<PoolBook>>,
}

impl CountingPool {
    /// Returns the recorded call counts.
    pub(crate) fn calls(&self) -> PoolCalls {
        self.book.lock().expect("lock pool book").calls
    }
}

/// Share guard that counts restoration on drop.
pub(crate) struct CountedShare {
    /// Shared pool book notified on drop.
    book: Arc<Mutex<PoolBook>>,
}

impl Drop for CountedShare {
    fn drop(&mut self) {
        if let Ok(mut book) = self.book.lock() {
            book.calls.restores += 1;
        }
    }
}

impl ColumnPool for CountingPool {
    type Batch = PoolColumns;
    type Share = CountedShare;

    fn share(&self, _share: WorkerShare) -> Self::Share {
        if let Ok(mut book) = self.book.lock() {
            book.calls.shares += 1;
        }
        CountedShare {
            book: Arc::clone(&self.book),
        }
    }

    fn for_share(&self, _share: &Self::Share) -> Self {
        self.clone()
    }

    fn list(&self, columns: Count) -> PoolColumns {
        if let Ok(mut book) = self.book.lock() {
            book.calls.lists += 1;
        }
        PoolColumns::with_capacity(columns)
    }

    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        if let Ok(mut book) = self.book.lock() {
            book.calls.takes += 1;
            book.calls.taken_columns += usize::from(columns);
            into.take_from(&mut book.columns, room, columns);
        }
    }

    fn take_retained(&self, room: RowCount, columns: Count, into: &mut PoolColumns) -> Count {
        if let Ok(mut book) = self.book.lock() {
            book.calls.takes += 1;
            book.calls.taken_columns += usize::from(columns);
        }
        let mut empty = PoolColumns::with_capacity(Count::from(0));
        into.take_from(&mut empty, room, columns);
        Count::from(usize::from(room).saturating_mul(usize::from(columns)))
    }

    fn recharge_retained(&self, _previous: Count, next: Count) -> Count {
        next
    }

    fn give(&self, columns: PoolColumns) {
        if let Ok(mut book) = self.book.lock() {
            book.calls.gives += 1;
            book.columns = columns;
        }
    }

    fn give_retained(&self, _retained_cells: Count, columns: PoolColumns) {
        self.give(columns);
    }
}
