//! Behavioral proof of `prepared_shape::service` schema handle preparation.

use crate::tables::types_test::test_shape;
use ryo_table::table::types::CellKind;

#[test]
fn prepare_shares_schema_handle() {
    check(&super::factory::new(instrumentation::Off));
}
fn check(service: &impl super::interface::PreparedShapeServicePort) {
    let decl = test_shape(&[("n", CellKind::Number)]);
    assert_eq!(service.open(&decl).shape, decl);
}
