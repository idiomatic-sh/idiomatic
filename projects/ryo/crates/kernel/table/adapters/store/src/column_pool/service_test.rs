//! Unit tests for `ColumnPoolService` size-class pooling, caps, worker shares, and retained tables.

use super::interface::ColumnPool as _;
use super::service::ColumnPoolService;
use super::types::{CellBudget, PoolColumns};
use crate::column_pool::interface::ColumnBuffers as _;
use crate::tables::constants::{POOL_CELLS, POOL_COLUMN_CAP};
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber, StoreFactory as _,
    StoredRead as _, TableWrite as _, Tables as _, WorkerShare,
};

#[test]
fn succeeds_buffer_within_cap_keeps_room_and_oversized_drops() {
    let pool = ColumnPoolService::new(Off);
    let _guard = pool.share(WorkerShare(Count::from(1)));

    // a_buffer_within_the_cap_keeps_its_room_emptied
    let mut cols = pool.list(Count::from(1));
    let mut col = Vec::with_capacity(64);
    col.push(CellWord::from(11_u64));
    let ptr = col.as_ptr();
    cols.as_mut_vec().push(col);
    pool.give(cols);
    assert_eq!(pool.current_pooled_cells(), CellBudget(64));

    let mut taken = pool.list(Count::from(1));
    pool.take(RowCount::from(64), Count::from(1), &mut taken);
    let reused = taken.into_vec().pop().expect("one column taken");
    assert_eq!(reused.len(), 0);
    assert_eq!(reused.as_ptr(), ptr);
    assert!(reused.capacity() >= 64);

    // a_list_past_the_cap_drops_its_room
    let oversized = Vec::<CellWord>::with_capacity(POOL_COLUMN_CAP + 1);
    let mut big_cols = pool.list(Count::from(1));
    big_cols.as_mut_vec().push(oversized);
    pool.give(big_cols);
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));
}

#[test]
fn keeps_tables_reuses_dropped_table_columns_and_enforces_caps() {
    let pool = ColumnPoolService::new(Off);
    let stores = crate::tables::worker_builder::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // a_dropped_table_is_kept_emptied_for_the_next_node
    let mut first = store.write(&prepared, RowCount::from(32));
    first.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let table = first.finish();
    store.release(table);
    assert!(pool.current_pooled_cells().0 >= 64);

    let mut second = store.write(&prepared, RowCount::from(32));
    second.row(&[CellWord::from(9_u64), CellWord::from(10_u64)]);
    let table2 = second.finish();
    let reader = store.read(&table2);
    assert_eq!(reader.rows(), RowCount::from(1));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(10_u64)
    );
    store.release(table2);

    // a_table_of_too_many_cells_is_dropped_not_pooled
    pool.clear_thread_pool();
    let mut huge = pool.list(Count::from(1));
    huge.as_mut_vec()
        .push(Vec::with_capacity(POOL_COLUMN_CAP + 16));
    pool.give(huge);
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));

    // a_table_of_too_many_kinds_is_dropped_not_pooled (outer list cap > 64)
    let mut wide_list: Vec<Vec<CellWord>> = Vec::with_capacity(128);
    wide_list.push(Vec::with_capacity(8));
    pool.give(PoolColumns::from_vec(wide_list));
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
    pool.give(PoolColumns::from_vec(batch));
    assert!(pool.current_pooled_cells().0 <= limit);
}

#[test]
fn keeps_indexes_rejects_zero_room_and_excess_columns() {
    let pool = ColumnPoolService::new(Off);
    let _guard = pool.share(WorkerShare(Count::from(8)));
    let limit = pool.current_limit().0;

    // a_buffer_of_no_room_is_not_pooled
    pool.give(PoolColumns::from_vec(vec![Vec::new()]));
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));

    // a_buffer_past_its_room_is_not_pooled
    pool.give(PoolColumns::from_vec(vec![Vec::with_capacity(
        POOL_COLUMN_CAP + 1,
    )]));
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));

    // a_pool_keeps_no_more_than_its_most
    let mut cols = Vec::new();
    let chunk = 4096_usize;
    let total_chunks = (limit / chunk) + 4;
    for _ in 0..total_chunks {
        cols.push(Vec::with_capacity(chunk));
    }
    pool.give(PoolColumns::from_vec(cols));
    assert!(pool.current_pooled_cells().0 <= limit);
    assert_eq!(pool.current_limit(), CellBudget(POOL_CELLS / 8));
}

#[test]
fn a_retained_table_takes_no_pooled_column() {
    let pool = ColumnPoolService::new(Off);
    let stores = crate::tables::worker_builder::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("v", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Prewarm the pool with one column of capacity 32.
    pool.give(PoolColumns::from_vec(vec![Vec::with_capacity(32)]));
    let before = pool.current_pooled_cells();
    assert_eq!(before, CellBudget(32));

    // Retained write leaves the pool completely untouched.
    let mut retained = store.write_retained(&prepared, RowCount::from(32));
    retained.row(&[CellWord::from(77_u64)]);
    let retained_table = retained.finish();
    assert_eq!(pool.current_pooled_cells(), before);
    assert_eq!(
        store
            .read(&retained_table)
            .cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(77_u64)
    );

    // Pooled write of the same shape consumes the prewarmed pooled column.
    let mut pooled = store.write(&prepared, RowCount::from(32));
    pooled.row(&[CellWord::from(88_u64)]);
    let pooled_table = pooled.finish();
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));
    store.release(pooled_table);
    store.release(retained_table);
}

#[test]
fn open_retained_accounts_against_pool_budget_evicts_excess_and_restores_on_drop() {
    let pool = ColumnPoolService::new(Off);
    let stores = crate::tables::worker_builder::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(8)));
    let limit = POOL_CELLS / 8;
    let shape = test_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Fill idle pool close to the 1/8 worker limit using valid pooled-cap chunks.
    let chunk = limit / 4;
    pool.give(PoolColumns::from_vec(vec![
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
    ]));
    assert_eq!(pool.current_pooled_cells(), CellBudget(chunk * 3));
    assert_eq!(pool.current_retained_cells(), CellBudget(0));

    // Opening a retained writer charges its exact cells against the pool budget and evicts excess idle cells.
    let retained_rows = chunk;
    let mut retained = store.write_retained(&prepared, RowCount::from(retained_rows));
    assert_eq!(
        pool.current_retained_cells(),
        CellBudget(retained_rows * 2),
        "retained writer must account both columns in pool.retained_cells"
    );
    assert!(
        pool.current_pooled_cells().0 + pool.current_retained_cells().0 <= limit,
        "pooled + retained cells must stay within the thread's pool budget"
    );
    // Writing 1 row into an oversized retained writer compacts on finish() and reconciles the charge
    // down to actual compact capacity without double-counting into idle pooled cells.
    retained.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let pooled_before_finish = pool.current_pooled_cells();
    let table = retained.finish();
    assert!(
        pool.current_retained_cells().0 > 0 && pool.current_retained_cells().0 < retained_rows * 2,
        "compacted retained finish must reconcile retained_cells down to compact capacity"
    );
    assert_eq!(
        pool.current_pooled_cells(),
        pooled_before_finish,
        "compacted retained finish must not return retained buffers into idle pooled_cells"
    );
    store.release(table);
    assert_eq!(pool.current_retained_cells(), CellBudget(0));

    // Zero-room retained writer grown via row() reconciles actual grown capacity at finish().
    let mut grown = store.write_retained(&prepared, RowCount::from(0));
    assert_eq!(pool.current_retained_cells(), CellBudget(0));
    for idx in 0_u64..128_u64 {
        grown.row(&[CellWord::from(idx), CellWord::from(idx + 1)]);
    }
    let grown_table = grown.finish();
    assert!(
        pool.current_retained_cells().0 >= 256,
        "grown retained table must account its actual final capacity against pool budget"
    );
    // While retained table is live, pool.give cannot exceed limit - retained_cells.
    pool.give(PoolColumns::from_vec(vec![
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
        Vec::with_capacity(chunk),
    ]));
    assert!(
        pool.current_pooled_cells().0 + pool.current_retained_cells().0 <= limit,
        "pool.give must respect remaining budget after retained allocations"
    );
    store.release(grown_table);
    assert_eq!(pool.current_retained_cells(), CellBudget(0));

    // Installing caller columns via TableWrite::column on a retained writer reconciles capacity immediately.
    let mut installed = store.write_retained(&prepared, RowCount::from(8));
    assert_eq!(pool.current_retained_cells(), CellBudget(16));
    let mut col_a = Vec::with_capacity(512);
    col_a.push(CellWord::from(10_u64));
    let mut col_b = Vec::with_capacity(512);
    col_b.push(CellWord::from(20_u64));
    installed.column(col_a);
    installed.column(col_b);
    assert_eq!(pool.current_retained_cells(), CellBudget(1024));
    let installed_table = installed.finish();
    store.release(installed_table);
    assert_eq!(pool.current_retained_cells(), CellBudget(0));

    // Dropping an unfinished retained writer also credits retained_cells back to 0.
    let abandoned = store.write_retained(&prepared, RowCount::from(64));
    assert_eq!(pool.current_retained_cells(), CellBudget(128));
    drop(abandoned);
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
    pool.give(PoolColumns::from_vec(vec![small, fit]));

    // Requesting 64 must pick the capacity-64 column (zero reallocation), leaving capacity-32 pooled.
    let mut taken = pool.list(Count::from(1));
    pool.take(RowCount::from(64), Count::from(1), &mut taken);
    let col = taken.into_vec().pop().expect("one column");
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
        worker_pool.give(PoolColumns::from_vec(vec![Vec::with_capacity(64)]));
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
                    for col in cols.as_mut_vec() {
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
