//! Unit tests for `worker_table` `TableService` constructors and metadata accessors.

use super::service::TableService;
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::interface::{TableHandles as _, TableView as _};
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, RowCount};
use std::rc::Rc;

#[test]
fn table_rows_and_shape_report_owned_metadata() {
    let shape = test_shape(&[("n", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let tables = Rc::new(TableService::new(pool, Off, room));
    let table = tables.wrap_owned(
        shape.clone(),
        RowCount::from(2),
        vec![vec![CellWord::from(1_u64), CellWord::from(2_u64)]],
    );
    assert_eq!(table.row_count(), RowCount::from(2));
    assert_eq!(table.shape(), Some(&shape));
}
