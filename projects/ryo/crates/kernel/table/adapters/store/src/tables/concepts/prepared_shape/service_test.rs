//! Behavioral proof of `prepared_shape::service` bounded `ColumnPool` fill reclamation and outlier cap.

use super::service::{prepare, return_fill_columns, take_fill_columns};
use crate::column_pool::interface::ColumnPool as _;
use crate::column_pool::service::ColumnPoolService;
use crate::column_pool::types::CellBudget;
use crate::tables::constants::MAX_SPARE_COLUMN_CAP;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, Count, WorkerShare};

#[test]
fn prepare_take_and_return_fill_columns_route_through_bounded_pool() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = prepare(&decl);
    assert_eq!(prepared.shape(), &decl);

    let pool = ColumnPoolService::new(Off);
    let _share = pool.share(WorkerShare(Count::from(1)));

    let mut col = Vec::with_capacity(16);
    col.push(CellWord::from(1_u64));
    let ptr = col.as_ptr();
    let outlier = Vec::<CellWord>::with_capacity(MAX_SPARE_COLUMN_CAP + 1);
    return_fill_columns(&pool, vec![col, outlier]);
    assert_eq!(
        pool.current_pooled_cells(),
        CellBudget(16),
        "outlier columns above MAX_SPARE_COLUMN_CAP must drop directly instead of entering the pool"
    );

    let taken = take_fill_columns(&pool, Count::from(1));
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].len(), 0);
    assert_eq!(taken[0].as_ptr(), ptr);
    assert_eq!(pool.current_pooled_cells(), CellBudget(0));
}
