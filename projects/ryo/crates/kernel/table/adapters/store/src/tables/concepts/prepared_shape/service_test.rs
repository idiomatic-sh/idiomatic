//! Behavioral proof of `prepared_shape::service` schema handle preparation.

use crate::tables::types_test::test_shape;
use ryo_table::table::types::CellKind;

#[test]
fn prepare_shares_schema_handle() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = super::factory::new(instrumentation::Off).open(&decl);
    assert_eq!(prepared.shape(), &decl);
}

use crate::tables::concepts::prepared_shape::interface::PreparedShapeServicePort as _;
