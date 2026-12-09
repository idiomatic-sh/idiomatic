//! Behavioral proof of `prepared_shape::service` spare column recycling.

use super::service::{prepare, return_spare, take_spare};
use crate::tables::types_test::test_shape;
use ryo_table::{CellKind, CellWord, Count};

#[test]
fn prepare_take_and_return_spare_preserve_allocation() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = prepare(&decl);
    assert_eq!(take_spare(&prepared, Count::from(1)).len(), 0);
    let mut col = Vec::with_capacity(16);
    col.push(CellWord::from(1_u64));
    let ptr = col.as_ptr();
    return_spare(prepared.spare(), vec![col]);
    let mut col2 = Vec::with_capacity(32);
    col2.push(CellWord::from(2_u64));
    let ptr2 = col2.as_ptr();
    return_spare(prepared.spare(), vec![col2]);
    assert_eq!(prepared.spare().borrow().len(), 2);

    let taken_second = take_spare(&prepared, Count::from(1));
    assert_eq!(taken_second.len(), 1);
    assert_eq!(taken_second[0].len(), 0);
    assert_eq!(taken_second[0].as_ptr(), ptr2);

    let taken_first = take_spare(&prepared, Count::from(1));
    assert_eq!(taken_first.len(), 1);
    assert_eq!(taken_first[0].len(), 0);
    assert_eq!(taken_first[0].as_ptr(), ptr);
}
