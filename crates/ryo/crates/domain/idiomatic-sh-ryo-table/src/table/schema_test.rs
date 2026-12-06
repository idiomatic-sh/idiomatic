use crate::table::service as table;
use crate::{CellKind, ColumnNumber, Shape, ShapeColumn};

#[test]
fn a_shape_is_send_and_sync() {
    const fn shared<T>()
    where
        T: Send + Sync,
    {
    }
    const { shared::<Shape>() }
}

#[test]
fn a_cloned_shape_shares_its_columns() {
    let shape = Shape::from(
        (0_u32..200)
            .map(|i| ShapeColumn {
                name: format!("column{i}").into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let clone = shape.clone();
    assert!(
        std::ptr::eq(table::columns(&shape), table::columns(&clone)),
        "clones share the full slice"
    );
    assert_eq!(
        table::column_number(&clone, table::name_literal(b"column199")),
        Ok(ColumnNumber::from(199)),
        "last ordinal"
    );
}
