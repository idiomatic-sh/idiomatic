//! Unit tests for `WorkerFiller` spare reclamation across failed and successful fills.

use super::interface::Writers as _;
use crate::column_pool::service::ColumnPoolService;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber, StoreFactory as _,
    StoredRead as _, TableError, TableFill, TableWrite, Tables as _, WorkerShare,
};

#[test]
fn reset_reclaims_a_local_population_even_if_the_visit_failed_before_index() {
    let pool = ColumnPoolService::new(Off);
    let stores = crate::tables::types_test::worker_builder::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // 1. First successful file fill produces columns whose backing returns to `prepared.spare` on drop.
    let mut first_fill = store.write_filled(&prepared);
    let mut c0 = Vec::with_capacity(64);
    c0.push(CellWord::from(1_u64));
    let mut c1 = Vec::with_capacity(64);
    c1.push(CellWord::from(2_u64));
    let saved_ptr_0 = c0.as_ptr();
    let saved_ptr_1 = c1.as_ptr();
    first_fill.column(c0);
    first_fill.column(c1);
    let first_slot = match store.filled(first_fill) {
        Ok(slot) => slot,
        Err(error) => panic!("first fill failed: {error:?}"),
    };
    let first_table = store.bound(&first_slot);
    drop(first_slot);
    store.release(first_table);
    assert!(pool.current_pooled_cells().0 >= 128);

    // 2. A malformed fill refused by `filled` drops its own submitted columns and automatically
    //    returns its unused available spares back to the bounded column pool.
    let writers = &store.parts.writers;
    let mut bad_fill = writers.open_filler(&prepared);
    bad_fill.column(vec![CellWord::from(99_u64)]);
    let refused = writers.validate_fill(bad_fill);
    assert_eq!(
        refused.err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );
    assert!(pool.current_pooled_cells().0 >= 128);

    // 3. Second file's fill takes the reclaimed buffers from the bounded pool without allocating.
    let mut second_fill = store.write_filled(&prepared);
    let mut reused_0 = second_fill.take();
    let mut reused_1 = second_fill.take();
    assert!(reused_0.as_ptr() == saved_ptr_0 || reused_0.as_ptr() == saved_ptr_1);
    assert!(reused_1.as_ptr() == saved_ptr_0 || reused_1.as_ptr() == saved_ptr_1);
    assert_ne!(reused_0.as_ptr(), reused_1.as_ptr());
    reused_0.push(CellWord::from(7_u64));
    reused_1.push(CellWord::from(8_u64));
    second_fill.column(reused_0);
    second_fill.column(reused_1);
    let second_slot = match store.filled(second_fill) {
        Ok(slot) => slot,
        Err(error) => panic!("second fill failed: {error:?}"),
    };
    let second_table = store.bound(&second_slot);
    assert_eq!(
        store
            .read(&second_table)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(8_u64)
    );
}

#[test]
fn write_take_column_reuses_pre_acquired_buffer_and_returns_displaced() {
    let pool = ColumnPoolService::new(Off);
    let stores = crate::tables::types_test::worker_builder::stores(pool.clone(), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Prewarm pool with two 64-word buffers and verify write -> take -> column keeps them intact.
    let mut first = store.write(&prepared, RowCount::from(64));
    let mut c0 = TableFill::take(&mut first);
    let mut c1 = TableFill::take(&mut first);
    assert!(c0.capacity() >= 64);
    assert!(c1.capacity() >= 64);
    let ptr0 = c0.as_ptr();
    let ptr1 = c1.as_ptr();
    c0.push(CellWord::from(10_u64));
    c1.push(CellWord::from(20_u64));
    TableFill::column(&mut first, c0);
    TableFill::column(&mut first, c1);
    let table1 = first.finish();
    assert_eq!(pool.current_pooled_cells().0, 0);
    store.release(table1);
    assert!(pool.current_pooled_cells().0 >= 128);

    // Second write -> take -> column reuses the exact pooled buffers without allocating.
    let mut second = store.write(&prepared, RowCount::from(64));
    let mut r0 = TableFill::take(&mut second);
    let mut r1 = TableFill::take(&mut second);
    assert!(r0.as_ptr() == ptr0 || r0.as_ptr() == ptr1);
    assert!(r1.as_ptr() == ptr0 || r1.as_ptr() == ptr1);
    assert_ne!(r0.as_ptr(), r1.as_ptr());
    r0.push(CellWord::from(30_u64));
    r1.push(CellWord::from(40_u64));
    TableFill::column(&mut second, r0);
    TableFill::column(&mut second, r1);
    let table2 = second.finish();
    assert_eq!(
        store
            .read(&table2)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(40_u64)
    );
    store.release(table2);

    // Displacing a pre-acquired slot with a fresh Vec returns the displaced buffer to the pool.
    let mut third = store.write(&prepared, RowCount::from(64));
    let pooled_before = pool.current_pooled_cells().0;
    TableWrite::column(&mut third, vec![CellWord::from(1_u64)]);
    assert!(pool.current_pooled_cells().0 >= pooled_before + 64);
    drop(third);
}

#[test]
fn binding_through_another_store_preserves_the_validation_workers_pool() {
    let source = ColumnPoolService::new(Off);
    let observer = ColumnPoolService::new(Off);
    let share = WorkerShare(Count::from(1));
    let mut owner =
        crate::tables::types_test::worker_builder::stores(source.clone(), Off).worker(share);
    let mut other =
        crate::tables::types_test::worker_builder::stores(observer.clone(), Off).worker(share);
    let prepared = owner.prepare(&test_shape(&[("n", CellKind::Number)]));
    let mut fill = owner.write_filled(&prepared);
    let mut values = Vec::with_capacity(64);
    values.push(CellWord::from(77_u64));
    TableFill::column(&mut fill, values);
    let slot = owner.filled(fill).expect("valid shape and lengths");
    let bound = other.bound(&slot);
    drop(slot);
    assert_eq!(
        other
            .read(&bound)
            .cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(77_u64)
    );
    assert_eq!(source.current_pooled_cells().0, 0);
    other.release(bound);
    assert!(source.current_pooled_cells().0 >= 64);
    assert_eq!(observer.current_pooled_cells().0, 0);
}
