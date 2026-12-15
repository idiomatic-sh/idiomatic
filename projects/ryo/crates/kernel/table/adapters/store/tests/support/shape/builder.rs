//! Convenience `Shape` constructor for integration tests.

use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ShapeColumn;

/// Constructs a `Shape` from `(name, kind)` pairs.
pub(crate) fn make_shape(columns: &[(&str, CellKind)]) -> Shape {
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
