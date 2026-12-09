//! Unit tests for `WorkerTable` type invariants, cloning and drop behavior.

use super::service::TableService;
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::worker_column::service::ColumnService;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, RowCount};
use std::rc::Rc;

#[test]
fn worker_table_clone_shares_inner_rc() {
    let shape = test_shape(&[("x", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let tables = TableService::new(
        pool,
        ColumnService::new(Off),
        PopulationService::new(
            RoomService::new(Rc::clone(&room), Off),
            IndexService::new(room, Off),
        ),
    );
    let table = tables.wrap_owned(shape, RowCount::from(1), vec![vec![CellWord::from(7_u64)]]);
    let cloned = table.clone();
    assert!(
        table
            .inner_rc()
            .zip(cloned.inner_rc())
            .is_some_and(|(left, right)| Rc::ptr_eq(left, right))
    );
}
