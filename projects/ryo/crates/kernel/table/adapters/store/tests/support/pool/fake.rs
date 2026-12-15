//! Counting `ColumnPoolServicePort` fake verifying batching, drop returns, and share restoration.

use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_pool::types::PoolColumns;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::tables::types::WorkerShare;
use std::sync::{Arc, Mutex};

/// Snapshot of call counts recorded by `CountingPool`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PoolCalls {
    /// Number of `share` calls.
    pub shares: usize,
    /// Most recently observed worker count.
    pub latest_workers: usize,
    /// Current retained capacity charged to the store.
    pub retained: usize,
    /// Number of share guard drops (`restore`).
    pub restores: usize,
    /// Guards restored before the bound handle was released.
    pub early_restores: usize,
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
    /// Pooled columns recycled into a cleared batch.
    columns: PoolColumns,
    /// Aggregate call counters.
    calls: PoolCalls,
}

/// External `ColumnPoolServicePort` implementation backed solely by `ryo_table`'s public `PoolColumns` API.
#[derive(Clone, Default)]
pub(crate) struct CountingPool {
    /// Shares one lifetime token with the guard once bound.
    _lease: Arc<()>,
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
    /// Every handle bound to this guard keeps a copy.
    lease: Arc<()>,
    /// Shared pool book notified on drop.
    book: Arc<Mutex<PoolBook>>,
}

impl Drop for CountedShare {
    fn drop(&mut self) {
        if let Ok(mut book) = self.book.lock() {
            book.calls.restores += 1;
            if Arc::strong_count(&self.lease) > 1 {
                book.calls.early_restores += 1;
            }
        }
    }
}

impl ColumnPoolServicePort for CountingPool {
    type Share = CountedShare;

    fn share(&self, share: WorkerShare) -> Self::Share {
        if let Ok(mut book) = self.book.lock() {
            book.calls.shares += 1;
            book.calls.latest_workers = usize::from(share.0);
        }
        CountedShare {
            lease: Arc::default(),
            book: Arc::clone(&self.book),
        }
    }

    fn for_share(&self, share: &Self::Share) -> Self {
        Self {
            _lease: Arc::clone(&share.lease),
            book: Arc::clone(&self.book),
        }
    }

    fn list(&self, columns: Count) -> PoolColumns {
        if let Ok(mut book) = self.book.lock() {
            book.calls.lists += 1;
        }
        PoolColumns(Vec::with_capacity(usize::from(columns)))
    }

    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        if let Ok(mut book) = self.book.lock() {
            book.calls.takes += 1;
            book.calls.taken_columns += usize::from(columns);
            for _ in 0..usize::from(columns) {
                let mut col = book.columns.0.pop().unwrap_or_default();
                col.clear();
                col.reserve_exact(usize::from(room));
                into.0.push(col);
            }
        }
    }

    fn take_retained(&self, room: RowCount, columns: Count, into: &mut PoolColumns) -> Count {
        if let Ok(mut book) = self.book.lock() {
            book.calls.takes += 1;
            book.calls.taken_columns += usize::from(columns);
            book.calls.retained += usize::from(room) * usize::from(columns);
        }
        into.0.extend(
            std::iter::repeat_with(|| Vec::with_capacity(usize::from(room)))
                .take(usize::from(columns)),
        );
        Count::from(usize::from(room).saturating_mul(usize::from(columns)))
    }

    fn recharge_retained(&self, previous: Count, next: Count) -> Count {
        let mut book = self.book.lock().expect("pool book");
        book.calls.retained -= usize::from(previous);
        book.calls.retained += usize::from(next);
        next
    }

    fn give(&self, columns: PoolColumns) {
        if let Ok(mut book) = self.book.lock() {
            book.calls.gives += 1;
            book.columns = columns;
        }
    }

    fn give_retained(&self, retained_cells: Count, columns: PoolColumns) {
        self.book.lock().expect("pool book").calls.retained -= usize::from(retained_cells);
        self.give(columns);
    }
}
