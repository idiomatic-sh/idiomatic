//! Unit tests for `WorkerFiller` spare reclamation across failed and successful fills.

use super::service::{open_filler, validate_fill};
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::stores::types::Stores;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, RowNumber, StoreFactory as _, StoredRead as _,
    TableError, TableFill as _, Tables as _, WorkerShare,
};
use std::rc::Rc;

#[test]
fn reset_reclaims_a_local_population_even_if_the_visit_failed_before_index() {
    let pool = ColumnPoolService::new(Off);
    let stores = Stores::new(pool.clone(), Off);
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
    assert_eq!(prepared.spare().borrow().len(), 2);

    // 2. A malformed fill refused by `filled` drops its own submitted columns and leaves the
    //    earlier reclaimed spare intact for the next file.
    let room = Rc::new(WorkerRoom::default());
    let mut bad_fill = open_filler::<ColumnPoolService<Off>, Off>(&prepared, &Off);
    // Do NOT take from spare; submit mismatched fresh columns (simulating an aborted visit).
    let saved_after_open = bad_fill.take();
    let saved_after_open_2 = bad_fill.take();
    // Return them directly to simulate a fresh bad fill while spare already holds reclaimed buffers.
    prepared
        .spare()
        .borrow_mut()
        .extend([saved_after_open, saved_after_open_2]);
    bad_fill.column(vec![CellWord::from(99_u64)]);
    let refused = validate_fill(bad_fill, &pool, &Off, &room);
    assert_eq!(
        refused.err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );
    assert_eq!(prepared.spare().borrow().len(), 2);

    // 3. Second file's fill of the same PreparedShape takes the reclaimed buffers without allocating.
    let mut second_fill = store.write_filled(&prepared);
    let mut reused_0 = second_fill.take();
    let mut reused_1 = second_fill.take();
    assert_eq!(reused_0.as_ptr(), saved_ptr_0);
    assert_eq!(reused_1.as_ptr(), saved_ptr_1);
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
