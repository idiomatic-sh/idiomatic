//! Unit tests for `ColumnPoolService` size-class pooling, caps, worker shares, and retained tables.

use super::service::ColumnPoolService;
use super::types::CellBudget;
use crate::column_pool::constants::{POOL_CELLS, POOL_COLUMN_CAP};
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_pool::types::PoolColumns;

use instrumentation::Off;
use ryo_table::table::types::{CellWord, Count, RowCount};
use ryo_table::tables::types::WorkerShare;
#[test]
fn succeeds_buffer_within_cap_keeps_room_and_oversized_drops() {
    let pool = ColumnPoolService::new(Off);
    let _guard = pool.share(WorkerShare(Count::from(1)));

    // a_buffer_within_the_cap_keeps_its_room_emptied
    let mut cols = pool.list(Count::from(1));
    let mut col = Vec::with_capacity(64);
    col.push(CellWord::from(11_u64));
    let ptr = col.as_ptr();
    cols.0.push(col);
    pool.give(cols);
    assert_eq!(pool.current_pooled_cells(), CellBudget(64));

    let mut taken = pool.list(Count::from(1));
    pool.take(RowCount::from(64), Count::from(1), &mut taken);
    let reused = taken.0.pop().expect("one column taken");
    assert_eq!(reused.len(), 0);
    assert_eq!(reused.as_ptr(), ptr);
    assert!(reused.capacity() >= 64);

    // a_list_past_the_cap_drops_its_room
    let oversized = Vec::<CellWord>::with_capacity(POOL_COLUMN_CAP + 1);
    let mut big_cols = pool.list(Count::from(1));
    big_cols.0.push(oversized);
    pool.give(big_cols);
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));
}

#[test]
fn keeps_tables_reuses_dropped_table_columns_and_enforces_caps() {
    let pool = ColumnPoolService::new(Off);
    let _guard = pool.share(WorkerShare(1.into()));
    let mut first = pool.list(2.into());
    pool.take(32.into(), 2.into(), &mut first);
    for col in &mut first.0 {
        col.push(CellWord::from(3_u64));
    }
    pool.give(first);
    assert!(pool.current_pooled_cells().0 >= 64);
    let mut second = pool.list(2.into());
    pool.take(32.into(), 2.into(), &mut second);
    assert_eq!(second.0.len(), 2);
    assert!(second.0.iter().all(Vec::is_empty));
    pool.give(second);

    // a_table_of_too_many_cells_is_dropped_not_pooled
    pool.clear_thread_pool();
    let mut huge = pool.list(Count::from(1));
    huge.0.push(Vec::with_capacity(POOL_COLUMN_CAP + 16));
    pool.give(huge);
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));

    // a_table_of_too_many_kinds_is_dropped_not_pooled (outer list cap > 64)
    let mut wide_list: Vec<Vec<CellWord>> = Vec::with_capacity(128);
    wide_list.push(Vec::with_capacity(8));
    pool.give(PoolColumns(wide_list));
    assert_eq!(pool.current_pooled_cells(), CellBudget(8));

    // the_pool_keeps_no_more_tables_than_its_cap
    pool.clear_thread_pool();
    let _share = pool.share(WorkerShare(Count::from(16)));
    let limit = pool.current_limit().0;
    let mut batch = Vec::new();
    let mut pushed = 0_usize;
    while pushed < limit + 4096 {
        batch.push(Vec::with_capacity(1024));
        pushed += 1024;
    }
    pool.give(PoolColumns(batch));
    assert!(pool.current_pooled_cells().0 <= limit);
}

#[test]
fn keeps_indexes_rejects_zero_room_and_excess_columns() {
    let pool = ColumnPoolService::new(Off);
    let _guard = pool.share(WorkerShare(Count::from(8)));
    let limit = pool.current_limit().0;

    // a_buffer_of_no_room_is_not_pooled
    pool.give(PoolColumns(vec![Vec::new()]));
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));

    // a_buffer_past_its_room_is_not_pooled
    pool.give(PoolColumns(vec![Vec::with_capacity(POOL_COLUMN_CAP + 1)]));
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));

    // a_pool_keeps_no_more_than_its_most
    let mut cols = Vec::new();
    let chunk = 4096_usize;
    let total_chunks = (limit / chunk) + 4;
    for _ in 0..total_chunks {
        cols.push(Vec::with_capacity(chunk));
    }
    pool.give(PoolColumns(cols));
    assert!(pool.current_pooled_cells().0 <= limit);
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS / 8));
}

#[test]
fn a_retained_table_takes_no_pooled_column() {
    let pool = ColumnPoolService::new(Off);
    let _guard = pool.share(WorkerShare(1.into()));
    // Prewarm the pool with one column of capacity 32.
    pool.give(PoolColumns(vec![Vec::with_capacity(32)]));
    let before = pool.current_pooled_cells();
    assert_eq!(before, CellBudget(32));

    // Retained write leaves the pool completely untouched.
    let mut retained = pool.list(1.into());
    let charge = pool.take_retained(32.into(), 1.into(), &mut retained);
    assert_eq!(pool.current_pooled_cells(), before);
    assert_eq!(usize::from(charge), 32);
    let mut pooled = pool.list(1.into());
    pool.take(32.into(), 1.into(), &mut pooled);
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));
    pool.give(pooled);
    pool.give_retained(charge, retained);
}

#[test]
fn open_retained_accounts_against_pool_budget_evicts_excess_and_restores_on_drop() {
    let pool = ColumnPoolService::new(Off);
    let _guard = pool.share(WorkerShare(8.into()));
    let limit = POOL_CELLS / 8;
    // Fill idle pool close to the 1/8 worker limit using valid pooled-cap chunks.
    let chunk = limit / 4;
    pool.give(PoolColumns(vec![
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
    ]));
    assert_eq!(pool.current_pooled_cells(), CellBudget(chunk * 3));
    assert_eq!(pool.current_retained_cells(), CellBudget(0));

    // Opening a retained writer charges its exact cells against the pool budget and evicts excess idle cells.
    let retained_rows = chunk;
    let mut retained = pool.list(2.into());
    let charge = pool.take_retained(RowCount::from(retained_rows), 2.into(), &mut retained);
    assert_eq!(
        pool.current_retained_cells(),
        CellBudget(retained_rows * 2),
        "retained writer must account both columns in pool.retained_cells"
    );
    assert!(
        pool.current_pooled_cells().0 + pool.current_retained_cells().0 <= limit,
        "pooled + retained cells must stay within the thread's pool budget"
    );
    let idle = pool.current_pooled_cells();
    let compact = pool.recharge_retained(charge, 2.into());
    assert_eq!(pool.current_retained_cells(), CellBudget(2));
    assert_eq!(pool.current_pooled_cells(), idle);
    pool.give_retained(compact, retained);
    assert_eq!(pool.current_retained_cells(), CellBudget(0));
    let grown = pool.recharge_retained(0.into(), 256.into());
    assert_eq!(pool.current_retained_cells(), CellBudget(256));
    // While retained table is live, pool.give cannot exceed limit - retained_cells.
    pool.give(PoolColumns(vec![
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
    ]));
    assert!(
        pool.current_pooled_cells().0 + pool.current_retained_cells().0 <= limit,
        "pool.give must respect remaining budget after retained allocations"
    );
    let installed = pool.recharge_retained(grown, 1024.into());
    assert_eq!(pool.current_retained_cells(), CellBudget(1024));
    pool.give_retained(installed, PoolColumns::default());
    assert_eq!(pool.current_retained_cells(), CellBudget(0));
}

#[test]
fn take_avoids_undersized_class_and_pool_share_handles_out_of_order_drop() {
    let pool = ColumnPoolService::new(Off);
    let initial_share = pool.share(WorkerShare(Count::from(1)));

    // Put a capacity-32 (class 5) and a capacity-64 (class 6) column into the pool.
    let small = Vec::<CellWord>::with_capacity(32);
    let fit = Vec::<CellWord>::with_capacity(64);
    let fit_ptr = fit.as_ptr();
    pool.give(PoolColumns(vec![small, fit]));

    // Requesting 64 must pick the capacity-64 column (zero reallocation), leaving capacity-32 pooled.
    let mut taken = pool.list(Count::from(1));
    pool.take(RowCount::from(64), Count::from(1), &mut taken);
    let col = taken.0.pop().expect("one column");
    assert_eq!(col.as_ptr(), fit_ptr);
    assert_eq!(pool.current_pooled_cells(), CellBudget(32));
    drop(initial_share);
    assert_eq!(pool.tracked_threads(), Count::from(0));

    // Out-of-order PoolShare drops keep the remaining active share limit and restore POOL_CELLS at end.
    let share_two = pool.share(WorkerShare(Count::from(2)));
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS / 2));
    let share_four = pool.share(WorkerShare(Count::from(4)));
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS / 4));
    drop(share_two);
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS / 4));
    drop(share_four);
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS));
    assert_eq!(pool.tracked_threads(), Count::from(0));
}

#[test]
fn give_from_shareless_thread_drops_without_inserting() {
    let pool = ColumnPoolService::new(Off);
    let worker_pool = pool.clone();
    let handle = std::thread::spawn(move || {
        worker_pool.give(PoolColumns(vec![Vec::with_capacity(64)]));
        assert_eq!(worker_pool.current_pooled_cells(), CellBudget(0));
    });
    if let Err(payload) = handle.join() {
        panic!("share-less worker thread panicked: {payload:?}");
    }
    assert_eq!(pool.tracked_threads(), Count::from(0));
}

#[test]
fn thread_churn_reclaims_exited_thread_entries_and_empty_give_skips_insert() {
    let pool = ColumnPoolService::new(Off);

    // Empty `give` returns immediately without inserting a thread entry.
    pool.give(PoolColumns::default());
    assert_eq!(pool.tracked_threads(), Count::from(0));

    // 32 short-lived threads share, take, give, and exit; registry drops back to 0 retained entries.
    for _ in 0_usize..32_usize {
        let worker_pool = pool.clone();
        let handle = std::thread::spawn(move || {
            let share = worker_pool.share(WorkerShare(Count::from(2)));
            let mut cols = worker_pool.list(Count::from(3));
            worker_pool.take(RowCount::from(64), Count::from(3), &mut cols);
            worker_pool.give(cols);
            assert!(worker_pool.current_pooled_cells().0 >= 192);
            drop(share);
        });
        if let Err(payload) = handle.join() {
            panic!("worker thread panicked: {payload:?}");
        }
    }
    assert_eq!(pool.tracked_threads(), Count::from(0));
}

#[test]
fn multi_threaded_concurrent_share_take_give_list_reclaims_cleanly() {
    let pool = ColumnPoolService::new(Off);
    let threads = 8_usize;
    let rounds = 64_usize;

    std::thread::scope(|scope| {
        for worker in 0..threads {
            let worker_pool = pool.clone();
            let _handle = scope.spawn(move || {
                let outer = worker_pool.share(WorkerShare(Count::from(threads)));
                for round in 0..rounds {
                    let inner = worker_pool.share(WorkerShare(Count::from(threads + 1)));
                    let width = Count::from((round % 4) + 1);
                    let rows = RowCount::from(16 * ((round + worker) % 8 + 1));
                    let mut cols = worker_pool.list(width);
                    worker_pool.take(rows, width, &mut cols);
                    for col in &mut cols.0 {
                        col.push(CellWord::from(u64::try_from(round).unwrap_or(0)));
                    }
                    worker_pool.give(cols);
                    drop(inner);
                }
                drop(outer);
            });
        }
    });

    assert_eq!(pool.tracked_threads(), Count::from(0));
}

#[test]
fn shares_bind_batches_to_the_worker_and_recycle_buffers() {
    let retained = Retained::default();
    check(&super::factory::new(Clone::clone(&retained)), &retained);
}
fn check(pool: &impl ColumnPoolServicePort, probe: &Retained) {
    let previous = Count::from(0);
    let next = Count::from(1);
    let charge = Count::from(1);
    assert_ne!(pool.recharge_retained(previous, next), charge);
    assert_eq!(
        pool.for_share(&pool.share(WorkerShare(1.into())))
            .recharge_retained(previous, next),
        charge
    );
    // The temporary share ended with the expression and released its slot.
    assert_eq!(pool.recharge_retained(previous, next), Count::from(0));
    let guard = pool.share(WorkerShare(2.into()));
    let worker = pool.for_share(&guard);
    let empty = PoolColumns(Vec::new());
    assert_eq!(pool.list(2.into()), empty);
    let mut batch = PoolColumns::default();
    let cleared = PoolColumns(vec![Vec::new(), Vec::new()]);
    assert_ne!(batch, cleared);
    pool.take(16.into(), 2.into(), &mut batch);
    assert_eq!(batch, cleared);
    let first = batch.0.first_mut().expect("first column");
    first.push(CellWord::from(8_u64));
    let pointer = first.as_ptr().addr();
    assert_ne!(probe.cells(), 32);
    pool.give(batch);
    assert_eq!(probe.cells(), 32);

    // The bound handle must still use the originating slot from a different thread.
    let reused = std::thread::scope(|scope| {
        scope
            .spawn(move || {
                let mut fresh = worker.list(2.into());
                worker.take(16.into(), 2.into(), &mut fresh);
                fresh
            })
            .join()
            .expect("worker slot available")
    });
    assert_eq!(reused, cleared);
    assert!(
        reused.0.iter().any(|col| col.as_ptr().addr() == pointer),
        "share retains both buffers"
    );

    let mut retained = PoolColumns::default();
    assert_eq!(
        pool.take_retained(8.into(), 1.into(), &mut retained),
        Count::from(8)
    );
    let charged = retained.0.first().expect("retained buffer").as_ptr();
    assert_eq!(pool.recharge_retained(8.into(), 9.into()), Count::from(9));
    assert_ne!(probe.cells(), 8);
    pool.give_retained(9.into(), retained);
    assert_eq!(probe.cells(), 8);
    let mut returned = PoolColumns::default();
    pool.take(8.into(), 1.into(), &mut returned);
    assert_eq!(
        returned.0.first().expect("reclaimed buffer").as_ptr(),
        charged
    );
}

#[test]
fn nested_shares_restore_the_budget_without_discarding_existing_stock() {
    let pool = ColumnPoolService::new(Off);
    let zero = pool.share(WorkerShare(0.into()));
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS));
    drop(zero);
    let outer = pool.share(WorkerShare(1.into()));
    let half = POOL_CELLS / 2;
    let chunk = 65_536_usize;
    let columns = std::iter::repeat_with(|| Vec::with_capacity(chunk))
        .take(half / chunk + 1)
        .collect();
    pool.give(PoolColumns(columns));
    let stocked = pool.current_pooled_cells();
    assert!(stocked.0 > half, "stock warmed above half of the budget");
    let first = pool.share(WorkerShare(2.into()));
    let second = pool.share(WorkerShare(2.into()));
    assert_eq!(pool.current_limit(), CellBudget(half));
    assert_eq!(pool.current_pooled_cells(), stocked);
    pool.give(PoolColumns(vec![Vec::with_capacity(1024)]));
    assert_eq!(pool.current_pooled_cells(), stocked);
    drop(second);
    assert_eq!(pool.current_limit(), CellBudget(half));
    drop(first);
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS));
    drop(outer);
}

#[test]
fn root_exposes_a_shareable_pool() {
    let pool = crate::factory::new(Off);
    let guard = pool.share(WorkerShare(1.into()));
    let mut columns = pool.for_share(&guard).list(2.into());
    pool.take(8.into(), 2.into(), &mut columns);
    assert_eq!(columns.0.len(), 2);
    pool.give(columns);
}

/// Observe the number of cells the pool actually retained in its last return.
#[derive(Clone, Default)]
struct Retained(std::sync::Arc<std::sync::atomic::AtomicU64>);

impl Retained {
    fn cells(&self) -> u64 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}
impl instrumentation::Instruments for Retained {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        if start == instrumentation::point_literal(b"store.pool.give") {
            let retained = counts
                .iter()
                .find(|item| item.name == instrumentation::count_literal(b"rows_out"))
                .expect("give records retained cells");
            self.0.store(
                u64::from(retained.value),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }
    fn outcome(&self, _: Self::Start, _: instrumentation::OutcomeName) {}
}
