//! Behavioral proof of `PreparedShape` handle construction.

use super::types::PreparedShape;
use crate::tables::types_test::test_shape;
use ryo_table::CellKind;

#[test]
fn prepared_shape_retains_shape_and_empty_spare() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = PreparedShape::from_shape(decl.clone());
    assert_eq!(prepared.shape(), &decl);
    assert!(prepared.spare().borrow().is_empty());
}
