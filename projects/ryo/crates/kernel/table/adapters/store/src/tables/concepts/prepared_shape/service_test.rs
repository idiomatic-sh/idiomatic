//! Behavioral proof of `prepared_shape::service` schema handle preparation.

use super::service::ShapeService;
use crate::tables::concepts::prepared_shape::interface::PrepareShape as _;
use crate::tables::types_test::test_shape;
use ryo_table::CellKind;

#[test]
fn prepare_shares_schema_handle() {
    let decl = test_shape(&[("n", CellKind::Number)]);
    let prepared = ShapeService::new(instrumentation::Off).open(&decl);
    assert_eq!(prepared.as_ref(), &decl);
}
