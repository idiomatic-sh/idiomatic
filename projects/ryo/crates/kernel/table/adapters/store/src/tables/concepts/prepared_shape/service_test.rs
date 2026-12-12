//! Behavioral proof of `prepared_shape::service` schema handle preparation.

use super::service::prepare;
use crate::tables::types_test::test_shape;
use ryo_table::CellKind;

#[test]
fn prepare_shares_schema_handle() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = prepare(&decl);
    assert_eq!(prepared.shape(), &decl);
}
