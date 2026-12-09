//! Behavioral proof of `prepared_shape::service` spare column recycling.

use super::service::{prepare, return_spare, take_spare};
use crate::tables::types_test::test_shape;
use ryo_table::{CellKind, CellWord};

#[test]
fn prepare_take_and_return_spare_preserve_allocation() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = prepare(&decl);
    assert_eq!(take_spare(&prepared).len(), 0);
    let mut col = Vec::with_capacity(16);
    col.push(CellWord::from(1_u64));
    let ptr = col.as_ptr();
    return_spare(prepared.spare(), vec![col]);
    let taken = take_spare(&prepared);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].len(), 0);
    assert_eq!(taken[0].as_ptr(), ptr);
}
