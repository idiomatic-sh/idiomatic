//! Unit tests for `WorkerTable` type invariants, cloning and drop behavior.
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort as _;
use crate::tables::types_test;
use instrumentation::Off;
use ryo_table::table::types::{CellKind, CellWord, RowCount};
use std::rc::Rc;

#[test]
fn worker_table_clone_shares_inner_rc() {
    let shape = types_test::test_shape(&[("x", CellKind::Number)]);
    let pool = types_test::pool::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let tables = types_test::context(pool, room);
    let table = tables.wrap_owned(shape, RowCount::from(1), vec![vec![CellWord::from(7_u64)]]);
    let cloned = table.clone();
    assert!(
        table
            .inner_rc()
            .zip(cloned.inner_rc())
            .is_some_and(|(left, right)| Rc::ptr_eq(left, right))
    );
}
