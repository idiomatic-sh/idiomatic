//! Unit tests for `worker_table` `TableService` constructors and metadata accessors.

use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::worker_reader::interface::TableView as _;
use crate::tables::concepts::worker_table::interface::TableHandles as _;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, RowCount};

#[test]
fn table_rows_and_shape_report_owned_metadata() {
    let shape = test_shape(&[("n", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let worker = ryo_table::StoreFactory::worker(
        &crate::tables::types_test::worker_builder::stores(pool, Off),
        ryo_table::WorkerShare(ryo_table::Count::from(1)),
    );
    let tables = &worker.parts.context;
    let table = tables.wrap_owned(
        shape.clone(),
        RowCount::from(2),
        vec![vec![CellWord::from(1_u64), CellWord::from(2_u64)]],
    );
    assert_eq!(table.row_count(), RowCount::from(2));
    assert_eq!(table.shape(), Some(&shape));
}
