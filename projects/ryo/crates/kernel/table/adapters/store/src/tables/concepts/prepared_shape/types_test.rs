//! Behavioral proof of `PreparedShape` handle construction.

use super::types::PreparedShape;
use crate::tables::types_test::test_shape;
use ryo_table::table::types::CellKind;

#[test]
fn prepared_shape_retains_shape_handle() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = PreparedShape::from_shape(decl.clone());
    assert_eq!(prepared.shape(), &decl);
}
