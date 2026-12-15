//! Distinguish named set operands with the same column kind.
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// A single named node column for one side of a set operation.
pub(crate) fn node_shape(name: &str) -> Shape {
    Shape::from(vec![ShapeColumn {
        name: name.to_owned().into(),
        kind: CellKind::Node,
    }])
}
