//! Behavioral proof of `prepared_shape::service` schema handle preparation.
use super::interface::PreparedShapeServicePort;
use crate::tables::types_test;
use instrumentation::Off;
use ryo_table::table::types::CellKind;

#[test]
fn prepare_shares_schema_handle() {
    check(&super::factory::new(Off));
}
fn check(service: &impl PreparedShapeServicePort) {
    let decl = types_test::test_shape(&[("n", CellKind::Number)]);
    assert_eq!(service.open(&decl).shape, decl);
}
