use crate::{CellKind, ColumnNumber, NameText, Shape, ShapeColumn, TableError};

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
        std::ptr::eq(shape.columns(), clone.columns()),
        "clones share the full slice"
    );
    assert_eq!(
        clone.column_number(NameText::literal(b"column199")),
        Ok(ColumnNumber::from(199)),
        "last ordinal"
    );
}

#[test]
fn a_column_past_the_row_is_refused() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "b".to_owned().into(),
        kind: CellKind::Flag,
    }]);
    assert_eq!(
        shape.column_number(NameText::literal(b"a")),
        Err(TableError::NoSuchColumn {
            name: "a".to_owned().into(),
            shape
        }),
        "missing column and original shape"
    );
}
