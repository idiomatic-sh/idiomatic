//! Unit tests for `Stores` factory (`StoreFactory`), pool share budgets and thread-safety bounds.

use crate::column_pool::interface::ColumnPool;
use crate::column_pool::service::ColumnPoolService;
use crate::column_pool::types::{CellBudget, PoolColumns};
use crate::tables::concepts::answer_rows::types::AnswerRows;
use crate::tables::concepts::packed_table::types::PackedTable;
use crate::tables::constants::POOL_CELLS;
use instrumentation::Off;
use ryo_table::{Count, RowCount, StoreFactory as _, WorkerShare};
use std::sync::{Arc, Mutex};

/// Recording pool wrapper verifying exact `WorkerShare` values passed by `Stores::worker`.
#[derive(Clone, Default)]
struct ShareRecordingPool {
    /// Shares observed by `ColumnPool::share`.
    recorded: Arc<Mutex<Vec<WorkerShare>>>,
    /// Underlying real pool service.
    inner: Option<ColumnPoolService<Off>>,
}

impl ShareRecordingPool {
    /// Creates a recording pool delegating to `ColumnPoolService::new(Off)`.
    fn new() -> Self {
        Self {
            recorded: Arc::new(Mutex::new(Vec::new())),
            inner: Some(ColumnPoolService::new(Off)),
        }
    }
}

impl ColumnPool for ShareRecordingPool {
    type Batch = PoolColumns;
    type Share = crate::column_pool::service::PoolShare;

    fn share(&self, share: WorkerShare) -> Self::Share {
        self.recorded.lock().expect("lock recorded").push(share);
        self.inner.as_ref().expect("inner pool").share(share)
    }

    fn for_share(&self, _share: &Self::Share) -> Self {
        self.clone()
    }

    fn list(&self, columns: Count) -> PoolColumns {
        self.inner.as_ref().expect("inner pool").list(columns)
    }

    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        self.inner
            .as_ref()
            .expect("inner pool")
            .take(room, columns, into);
    }

    fn take_retained(&self, room: RowCount, columns: Count, into: &mut PoolColumns) -> Count {
        self.inner
            .as_ref()
            .expect("inner pool")
            .take_retained(room, columns, into)
    }

    fn recharge_retained(&self, previous: Count, next: Count) -> Count {
        self.inner
            .as_ref()
            .expect("inner pool")
            .recharge_retained(previous, next)
    }

    fn give(&self, columns: PoolColumns) {
        self.inner.as_ref().expect("inner pool").give(columns);
    }

    fn give_retained(&self, retained_cells: Count, columns: PoolColumns) {
        self.inner
            .as_ref()
            .expect("inner pool")
            .give_retained(retained_cells, columns);
    }
}

#[test]
fn a_store_takes_its_share_of_the_pool() {
    let pool = ShareRecordingPool::new();
    let inner = pool.inner.as_ref().expect("inner pool");
    let stores = crate::tables::types_test::worker_builder::stores(pool.clone(), Off);

    // Zero share counts as one (full budget).
    {
        let _zero_store = stores.worker(WorkerShare(Count::from(0)));
        assert_eq!(inner.current_limit(), CellBudget(POOL_CELLS));
    }

    // Prewarm above half budget under share=1.
    let worker_one = stores.worker(WorkerShare(Count::from(1)));
    assert_eq!(inner.current_limit(), CellBudget(POOL_CELLS));
    let half = POOL_CELLS / 2;
    let chunk = 65_536_usize;
    let mut prewarm = Vec::new();
    let mut total = 0_usize;
    while total <= half {
        prewarm.push(Vec::with_capacity(chunk));
        total += chunk;
    }
    pool.give(PoolColumns::from_vec(prewarm));
    let stocked = inner.current_pooled_cells().0;
    assert!(stocked > half);

    // Open two nested stores with share=2 on this thread: stock survives, new excess returns are discarded.
    {
        let shard_a = stores.worker(WorkerShare(Count::from(2)));
        let shard_b = stores.worker(WorkerShare(Count::from(2)));
        assert_eq!(inner.current_limit(), CellBudget(half));
        assert_eq!(inner.current_pooled_cells().0, stocked);

        // Returning another column while already above half must discard it.
        pool.give(PoolColumns::from_vec(vec![Vec::with_capacity(1024)]));
        assert_eq!(inner.current_pooled_cells().0, stocked);

        // LIFO drop restores the previous limit only when the outer nested guard drops.
        drop(shard_b);
        assert_eq!(inner.current_limit(), CellBudget(half));
        drop(shard_a);
    }
    assert_eq!(inner.current_limit(), CellBudget(POOL_CELLS));
    drop(worker_one);

    let recorded = pool.recorded.lock().expect("lock recorded");
    assert_eq!(
        recorded.as_slice(),
        &[
            WorkerShare(Count::from(0)),
            WorkerShare(Count::from(1)),
            WorkerShare(Count::from(2)),
            WorkerShare(Count::from(2)),
        ]
    );
}

#[test]
fn stores_is_send_and_sync_and_sendable_forms_cross_threads() {
    const fn require_send_sync<T>()
    where
        T: Send + Sync,
    {
    }
    const fn require_clone<T>()
    where
        T: Clone,
    {
    }

    require_send_sync::<TestFactory<ColumnPoolService<Off>, Off>>();
    require_clone::<TestFactory<ColumnPoolService<Off>, Off>>();
    require_send_sync::<PackedTable>();
    require_send_sync::<AnswerRows>();

    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let _worker = stores.worker(WorkerShare(Count::from(1)));
}

/// Factory for the selected test pool and recorder.
type TestFactory<P, I> =
    crate::Stores<P, I, crate::tables::types_test::worker_builder::TableWorker<I>>;
