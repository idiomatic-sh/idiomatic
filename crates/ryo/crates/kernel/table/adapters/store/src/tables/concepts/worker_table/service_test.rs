//! Unit tests for `worker_table` `TableService` constructors and metadata accessors.

use super::service::{TableService, table_rows, table_shape};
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
fn table_rows_and_shape_report_owned_metadata() {
    let shape = test_shape(&[("n", CellKind::Number)]);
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
    let table = tables.wrap_owned(
        shape.clone(),
        RowCount::from(2),
        vec![vec![CellWord::from(1_u64), CellWord::from(2_u64)]],
    );
    assert_eq!(table_rows(&table), RowCount::from(2));
    assert_eq!(table_shape(&table), Some(&shape));
}
