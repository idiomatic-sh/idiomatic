//! Unit tests for `worker_table` constructors and metadata accessors.

use super::service::{from_owned, table_rows, table_shape};
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, RowCount};
use std::rc::Rc;

#[test]
fn table_rows_and_shape_report_owned_metadata() {
    let shape = test_shape(&[("n", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let table = from_owned(
        shape.clone(),
        RowCount::from(2),
        vec![vec![CellWord::from(1_u64), CellWord::from(2_u64)]],
        pool,
        Off,
        room,
    );
    assert_eq!(table_rows(&table), RowCount::from(2));
    assert_eq!(table_shape(&table), Some(&shape));
}
