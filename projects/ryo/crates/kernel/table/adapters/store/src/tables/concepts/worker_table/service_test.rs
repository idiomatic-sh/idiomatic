//! Unit tests for `worker_table` `TableService` constructors and metadata accessors.

use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::RowCount;
use std::rc::Rc;

#[test]
fn table_rows_and_shape_report_owned_metadata() {
    let shape = test_shape(&[("n", CellKind::Number)]);
    let pool = crate::tables::types_test::pool::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let tables = crate::tables::types_test::context(pool, room);
    let table = tables.wrap_owned(
        shape.clone(),
        RowCount::from(2),
        vec![vec![CellWord::from(1_u64), CellWord::from(2_u64)]],
    );
    assert_eq!(RowCount::from(&table), RowCount::from(2));
    assert_eq!(table.shape(), Some(&shape));
}

use crate::tables::concepts::worker_table::interface::WorkerTableServicePort as _;
