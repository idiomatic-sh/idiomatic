//! Unit tests for `StorePoint` conversions and shared test shape helper.

use super::constants::{POINT_FACTORY_WORKER, POINT_TABLES_FILLED};
use super::types::StorePoint;
use instrumentation::PointName;
use ryo_table::{CellKind, CellWord, Shape, ShapeColumn};

/// Constructs a `Shape` from `(name, kind)` pairs for unit tests.
pub(crate) fn test_shape(columns: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        columns
            .iter()
            .map(|&(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}

/// Packs `(file, local)` into a 64-bit `Node` cell word for unit tests.
pub(crate) fn test_node(file: u64, local: u64) -> CellWord {
    CellWord::from((file << 32_u32) + local)
}

#[test]
fn store_point_converts_to_stable_point_names() {
    assert_eq!(
        PointName::from(StorePoint::FactoryWorker),
        POINT_FACTORY_WORKER
    );
    assert_eq!(
        PointName::from(StorePoint::TablesFilled),
        POINT_TABLES_FILLED
    );
}
